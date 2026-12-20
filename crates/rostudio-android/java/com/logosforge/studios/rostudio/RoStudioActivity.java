package com.logosforge.studios.rostudio;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInstaller;
import android.database.Cursor;
import android.graphics.Insets;
import android.hardware.input.InputManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.text.SpannableStringBuilder;
import android.view.Display;
import android.view.DisplayCutout;
import android.view.Gravity;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.List;

/**
 * Clean-room NativeActivity host for Ro-Studio on Android.
 *
 * Manages soft-keyboard IME proxying, hardware mouse detection, API 26+ pointer
 * capture, uncaptured mouse forwarding (including batched historical samples),
 * window/IME/cutout inset delivery, high refresh rate selection, SAF picker
 * callbacks, MCP foreground service toggling, and crash exit timestamping.
 */
public class RoStudioActivity extends NativeActivity {
    private static final int SAF_CREATE_DOC_REQUEST_CODE = 0x5253;
    private static final int SAF_OPEN_DOC_REQUEST_CODE = 0x5254;
    private static final String PREFS_NAME = "rostudio_runtime_state";
    private static final String KEY_LAST_CRASH_TS = "last_crash_exit_ts";

    private static native void nativeImeCommitText(String text);
    private static native void nativeImeDelete(int before, int after);
    private static native void nativeImeKey(int keyCode, boolean down);
    private static native void nativeImeAction(int action);
    private static native void nativeImeMoveCursor(int delta);
    private static native void nativeHardwareKey(int keyCode, int metaState, boolean down, boolean repeat);
    private static native void nativeMouseCapture(
            int action,
            float dx,
            float dy,
            int buttonState,
            int actionButton,
            float scrollX,
            float scrollY,
            float absX,
            float absY,
            boolean isCaptured
    );
    private static native void nativeHardwareMouseDetected(boolean active);
    private static native void nativePointerCaptureChanged(boolean hasCapture);
    private static native void nativeImeVisibility(boolean visible, int bottomInsetPx);
    private static native void nativeDisplayCutoutInsets(int left, int top, int right, int bottom);
    private static native void nativeOnLifecycle(int state);
    private static native void nativeOnTrimMemory(int level);
    private static native void nativeOnSafDocumentCreated(String uri);
    private static native void nativeOnSafDocumentOpened(String payload);
    private static native String nativeGetScreenNodesJson();
    private static native boolean nativePerformAccessibilityAction(int nodeId, String action);

    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private ImeProxyView imeProxyView;
    private PointerCaptureView captureView;
    private InputManager inputManager;
    private InputManager.InputDeviceListener inputDeviceListener;
    private boolean pointerCaptureWanted = false;
    private boolean pointerCaptureActive = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        recordLastCrashTimestamp();
        selectHighestRefreshRate();
        attachOverlayViews();
        installWindowInsetsListener();
        installInputDeviceListener();
    }

    @Override
    protected void onResume() {
        super.onResume();
        safeNotifyLifecycle(3);
        refreshHardwareMouseState();
        if (pointerCaptureWanted) {
            setPointerCapture(true);
        }
    }

    @Override
    protected void onPause() {
        safeNotifyLifecycle(1);
        super.onPause();
    }

    @Override
    protected void onStop() {
        safeNotifyLifecycle(2);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        if (inputManager != null && inputDeviceListener != null) {
            try {
                inputManager.unregisterInputDeviceListener(inputDeviceListener);
            } catch (Throwable ignored) {
            }
        }
        super.onDestroy();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        try {
            nativeOnTrimMemory(level);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onLowMemory() {
        super.onLowMemory();
        try {
            nativeOnTrimMemory(TRIM_MEMORY_COMPLETE);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus && pointerCaptureWanted && captureView != null) {
            captureView.requestFocus();
            captureView.requestPointerCapture();
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event != null && isHardwareKeyboardEvent(event)) {
            int action = event.getAction();
            if (action == KeyEvent.ACTION_DOWN || action == KeyEvent.ACTION_UP) {
                try {
                    nativeHardwareKey(
                            event.getKeyCode(),
                            event.getMetaState(),
                            action == KeyEvent.ACTION_DOWN,
                            event.getRepeatCount() > 0
                    );
                } catch (UnsatisfiedLinkError ignored) {
                }
            }
        }
        return super.dispatchKeyEvent(event);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent ev) {
        if (ev != null && isMouseEvent(ev) && !pointerCaptureActive) {
            forwardUncapturedMouseEvent(ev);
        }
        return super.dispatchGenericMotionEvent(ev);
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent ev) {
        if (ev != null && isMouseEvent(ev) && !pointerCaptureActive) {
            forwardUncapturedMouseEvent(ev);
        }
        return super.dispatchTouchEvent(ev);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == SAF_CREATE_DOC_REQUEST_CODE) {
            String uriStr = "";
            if (resultCode == Activity.RESULT_OK && data != null && data.getData() != null) {
                uriStr = data.getData().toString();
            }
            try {
                nativeOnSafDocumentCreated(uriStr);
            } catch (UnsatisfiedLinkError ignored) {
            }
        } else if (requestCode == SAF_OPEN_DOC_REQUEST_CODE) {
            String payload = handleSafOpenResult(resultCode, data);
            try {
                nativeOnSafDocumentOpened(payload);
            } catch (UnsatisfiedLinkError ignored) {
            }
        }
    }

    // ---- JNI-invoked helpers from Rust ----

    public void setDisplayCutoutMode(final int mode) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return;
        }
        mainHandler.post(() -> {
            Window window = getWindow();
            if (window == null) {
                return;
            }
            WindowManager.LayoutParams lp = window.getAttributes();
            if (mode == 0) {
                lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER;
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
            } else {
                lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            }
            window.setAttributes(lp);
        });
    }

    public void setPointerCapture(final boolean capture) {
        pointerCaptureWanted = capture;
        mainHandler.post(() -> {
            if (captureView == null) {
                return;
            }
            if (capture) {
                captureView.requestFocus();
                captureView.requestPointerCapture();
            } else {
                captureView.releasePointerCapture();
            }
        });
    }

    public void setImeOpen(final boolean open) {
        mainHandler.post(() -> {
            if (imeProxyView == null) {
                return;
            }
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm == null) {
                return;
            }
            if (open) {
                imeProxyView.requestFocus();
                imm.showSoftInput(imeProxyView, InputMethodManager.SHOW_IMPLICIT);
            } else {
                imm.hideSoftInputFromWindow(imeProxyView.getWindowToken(), 0);
            }
        });
    }

    public void resetImeComposing() {
        mainHandler.post(() -> {
            if (imeProxyView == null) {
                return;
            }
            imeProxyView.resetTextState();
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm != null) {
                imm.restartInput(imeProxyView);
            }
        });
    }

    public void updateSurroundingText(final String text, final int start, final int end) {
        mainHandler.post(() -> {
            if (imeProxyView != null) {
                imeProxyView.syncSurrounding(text == null ? "" : text, start, end);
            }
        });
    }

    public void setMcpForegroundServiceActive(final boolean active) {
        mainHandler.post(() -> {
            Intent intent = new Intent(this, McpForegroundService.class);
            if (active) {
                intent.setAction(McpForegroundService.ACTION_START);
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    startForegroundService(intent);
                } else {
                    startService(intent);
                }
            } else {
                intent.setAction(McpForegroundService.ACTION_STOP);
                startService(intent);
            }
        });
    }

    public String installApk(String apkPath) {
        if (apkPath == null || apkPath.isEmpty()) {
            return "error:empty apk path";
        }
        File apkFile = new File(apkPath);
        if (!apkFile.isFile()) {
            return "error:apk file not found";
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                && !getPackageManager().canRequestPackageInstalls()) {
            Intent settingsIntent = new Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + getPackageName())
            );
            settingsIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(settingsIntent);
            return "permission_requested";
        }
        PackageInstaller.Session session = null;
        try {
            PackageInstaller installer = getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setSize(apkFile.length());
            int sessionId = installer.createSession(params);
            session = installer.openSession(sessionId);
            try (InputStream in = new FileInputStream(apkFile);
                 OutputStream out = session.openWrite("rostudio_update.apk", 0, apkFile.length())) {
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) {
                    out.write(buf, 0, n);
                }
                session.fsync(out);
            }
            Intent callbackIntent = new Intent(this, RoStudioActivity.class);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE;
            PendingIntent pending = PendingIntent.getActivity(this, sessionId, callbackIntent, flags);
            session.commit(pending.getIntentSender());
            return "installing";
        } catch (Exception e) {
            if (session != null) {
                try {
                    session.abandon();
                } catch (Throwable ignored) {
                }
            }
            return "error:" + e.getMessage();
        }
    }

    public void restartApp() {
        mainHandler.post(() -> {
            Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
            if (launch != null) {
                launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                startActivity(launch);
            }
            finishAndRemoveTask();
            Runtime.getRuntime().exit(0);
        });
    }

    public void exitApp() {
        mainHandler.post(() -> {
            finishAndRemoveTask();
            Runtime.getRuntime().exit(0);
        });
    }

    // ---- Internal setup helpers ----

    private void safeNotifyLifecycle(int state) {
        try {
            nativeOnLifecycle(state);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    private void attachOverlayViews() {
        View decor = getWindow() != null ? getWindow().getDecorView() : null;
        if (!(decor instanceof ViewGroup)) {
            return;
        }
        ViewGroup root = (ViewGroup) decor;

        imeProxyView = new ImeProxyView(this);
        FrameLayout.LayoutParams imeParams = new FrameLayout.LayoutParams(1, 1, Gravity.TOP | Gravity.START);
        root.addView(imeProxyView, imeParams);

        captureView = new PointerCaptureView(this);
        FrameLayout.LayoutParams capParams = new FrameLayout.LayoutParams(1, 1, Gravity.TOP | Gravity.START);
        root.addView(captureView, capParams);
    }

    private void installWindowInsetsListener() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        View decor = window.getDecorView();
        decor.setOnApplyWindowInsetsListener((v, insets) -> {
            pushInsetsToNative(insets);
            return v.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private void pushInsetsToNative(WindowInsets insets) {
        if (insets == null) {
            return;
        }
        boolean imeVisible = false;
        int imeBottom = 0;
        int cutLeft = 0;
        int cutTop = 0;
        int cutRight = 0;
        int cutBottom = 0;

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            imeVisible = insets.isVisible(WindowInsets.Type.ime());
            Insets ime = insets.getInsets(WindowInsets.Type.ime());
            imeBottom = Math.max(0, ime.bottom);
            Insets cutout = insets.getInsets(WindowInsets.Type.displayCutout());
            cutLeft = Math.max(0, cutout.left);
            cutTop = Math.max(0, cutout.top);
            cutRight = Math.max(0, cutout.right);
            cutBottom = Math.max(0, cutout.bottom);
        } else {
            imeBottom = Math.max(0, getLegacyImeBottom(insets));
            imeVisible = imeBottom > 120;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                DisplayCutout dc = insets.getDisplayCutout();
                if (dc != null) {
                    cutLeft = Math.max(0, dc.getSafeInsetLeft());
                    cutTop = Math.max(0, dc.getSafeInsetTop());
                    cutRight = Math.max(0, dc.getSafeInsetRight());
                    cutBottom = Math.max(0, dc.getSafeInsetBottom());
                }
            }
        }

        try {
            nativeImeVisibility(imeVisible, imeBottom);
            nativeDisplayCutoutInsets(cutLeft, cutTop, cutRight, cutBottom);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    @SuppressWarnings("deprecation")
    private static int getLegacyImeBottom(WindowInsets insets) {
        return Math.max(0, insets.getSystemWindowInsetBottom() - insets.getStableInsetBottom());
    }

    private void selectHighestRefreshRate() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        Display display = getActiveDisplay();
        if (display == null) {
            return;
        }
        Display.Mode current = display.getMode();
        Display.Mode best = current;
        for (Display.Mode mode : display.getSupportedModes()) {
            if (mode.getPhysicalWidth() == current.getPhysicalWidth()
                    && mode.getPhysicalHeight() == current.getPhysicalHeight()
                    && mode.getRefreshRate() > best.getRefreshRate()) {
                best = mode;
            }
        }
        if (best.getModeId() != current.getModeId()) {
            WindowManager.LayoutParams lp = window.getAttributes();
            lp.preferredDisplayModeId = best.getModeId();
            window.setAttributes(lp);
        }
    }

    @SuppressWarnings("deprecation")
    private Display getActiveDisplay() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            return getDisplay();
        }
        WindowManager wm = getWindowManager();
        return wm != null ? wm.getDefaultDisplay() : null;
    }

    private void installInputDeviceListener() {
        inputManager = (InputManager) getSystemService(Context.INPUT_SERVICE);
        if (inputManager == null) {
            return;
        }
        inputDeviceListener = new InputManager.InputDeviceListener() {
            @Override
            public void onInputDeviceAdded(int deviceId) {
                refreshHardwareMouseState();
            }

            @Override
            public void onInputDeviceRemoved(int deviceId) {
                refreshHardwareMouseState();
            }

            @Override
            public void onInputDeviceChanged(int deviceId) {
                refreshHardwareMouseState();
            }
        };
        inputManager.registerInputDeviceListener(inputDeviceListener, mainHandler);
        refreshHardwareMouseState();
    }

    private void refreshHardwareMouseState() {
        boolean found = false;
        if (inputManager != null) {
            for (int id : inputManager.getInputDeviceIds()) {
                InputDevice dev = inputManager.getInputDevice(id);
                if (dev == null || dev.isVirtual()) {
                    continue;
                }
                int src = dev.getSources();
                if ((src & InputDevice.SOURCE_MOUSE) == InputDevice.SOURCE_MOUSE
                        || (src & InputDevice.SOURCE_MOUSE_RELATIVE) == InputDevice.SOURCE_MOUSE_RELATIVE
                        || (src & InputDevice.SOURCE_TOUCHPAD) == InputDevice.SOURCE_TOUCHPAD) {
                    found = true;
                    break;
                }
            }
        }
        try {
            nativeHardwareMouseDetected(found);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    private void recordLastCrashTimestamp() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return;
        }
        try {
            ActivityManager am = (ActivityManager) getSystemService(Context.ACTIVITY_SERVICE);
            if (am == null) {
                return;
            }
            List<ApplicationExitInfo> exits = am.getHistoricalProcessExitReasons(getPackageName(), 0, 5);
            if (exits == null || exits.isEmpty()) {
                return;
            }
            for (ApplicationExitInfo info : exits) {
                int reason = info.getReason();
                if (reason == ApplicationExitInfo.REASON_CRASH
                        || reason == ApplicationExitInfo.REASON_CRASH_NATIVE
                        || reason == ApplicationExitInfo.REASON_ANR
                        || reason == ApplicationExitInfo.REASON_LOW_MEMORY) {
                    SharedPreferences prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
                    prefs.edit().putLong(KEY_LAST_CRASH_TS, info.getTimestamp()).apply();
                    break;
                }
            }
        } catch (Throwable ignored) {
        }
    }

    private static boolean isHardwareKeyboardEvent(KeyEvent event) {
        InputDevice dev = event.getDevice();
        return dev != null && !dev.isVirtual() && dev.getKeyboardType() != InputDevice.KEYBOARD_TYPE_NONE;
    }

    private static boolean isMouseEvent(MotionEvent ev) {
        int src = ev.getSource();
        return (src & InputDevice.SOURCE_MOUSE) == InputDevice.SOURCE_MOUSE
                || (src & InputDevice.SOURCE_MOUSE_RELATIVE) == InputDevice.SOURCE_MOUSE_RELATIVE;
    }

    private void forwardUncapturedMouseEvent(MotionEvent ev) {
        int action = ev.getActionMasked();
        int buttons = ev.getButtonState();
        int actionButton = ev.getActionButton();
        float scrollX = action == MotionEvent.ACTION_SCROLL ? ev.getAxisValue(MotionEvent.AXIS_HSCROLL) : 0f;
        float scrollY = action == MotionEvent.ACTION_SCROLL ? ev.getAxisValue(MotionEvent.AXIS_VSCROLL) : 0f;

        int history = ev.getHistorySize();
        for (int i = 0; i < history; i++) {
            try {
                nativeMouseCapture(
                        MotionEvent.ACTION_MOVE,
                        0f,
                        0f,
                        buttons,
                        0,
                        0f,
                        0f,
                        ev.getHistoricalX(i),
                        ev.getHistoricalY(i),
                        false
                );
            } catch (UnsatisfiedLinkError ignored) {
                return;
            }
        }
        try {
            nativeMouseCapture(
                    action,
                    0f,
                    0f,
                    buttons,
                    actionButton,
                    scrollX,
                    scrollY,
                    ev.getX(),
                    ev.getY(),
                    false
            );
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    private String handleSafOpenResult(int resultCode, Intent data) {
        if (resultCode != Activity.RESULT_OK || data == null) {
            return "";
        }
        StringBuilder out = new StringBuilder();
        ClipData clip = data.getClipData();
        if (clip != null && clip.getItemCount() > 0) {
            for (int i = 0; i < clip.getItemCount(); i++) {
                Uri uri = clip.getItemAt(i).getUri();
                if (uri != null) {
                    appendPickedUri(out, uri);
                }
            }
        } else if (data.getData() != null) {
            appendPickedUri(out, data.getData());
        }
        return out.toString();
    }

    private void appendPickedUri(StringBuilder out, Uri uri) {
        try {
            File pickedDir = new File(getCacheDir(), "picked");
            if (!pickedDir.exists()) {
                pickedDir.mkdirs();
            }
            String name = queryDisplayName(uri);
            if (name == null || name.isEmpty()) {
                name = "picked_" + System.currentTimeMillis();
            }
            name = name.replace('/', '_').replace('\\', '_');
            File dst = new File(pickedDir, name);
            ContentResolver cr = getContentResolver();
            try (InputStream in = cr.openInputStream(uri);
                 OutputStream fos = new FileOutputStream(dst)) {
                if (in == null) {
                    out.append("ERR:Unable to open stream for ").append(uri).append('\n');
                    return;
                }
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) {
                    fos.write(buf, 0, n);
                }
            }
            out.append(dst.getAbsolutePath()).append('\n');
        } catch (Exception e) {
            out.append("ERR:").append(e.getMessage()).append('\n');
        }
    }

    private String queryDisplayName(Uri uri) {
        try (Cursor cursor = getContentResolver().query(
                uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                return cursor.getString(0);
            }
        } catch (Throwable ignored) {
        }
        return null;
    }

    // ---- Focusable PointerCaptureView (API 26+) ----

    private final class PointerCaptureView extends View {
        PointerCaptureView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public void onPointerCaptureChange(boolean hasCapture) {
            super.onPointerCaptureChange(hasCapture);
            pointerCaptureActive = hasCapture;
            try {
                nativePointerCaptureChanged(hasCapture);
            } catch (UnsatisfiedLinkError ignored) {
            }
        }

        @Override
        public boolean onCapturedPointerEvent(MotionEvent event) {
            if (event == null) {
                return false;
            }
            int action = event.getActionMasked();
            int buttons = event.getButtonState();
            int actionButton = event.getActionButton();
            float scrollX = action == MotionEvent.ACTION_SCROLL ? event.getAxisValue(MotionEvent.AXIS_HSCROLL) : 0f;
            float scrollY = action == MotionEvent.ACTION_SCROLL ? event.getAxisValue(MotionEvent.AXIS_VSCROLL) : 0f;

            float dx = event.getX();
            float dy = event.getY();
            int history = event.getHistorySize();
            for (int i = 0; i < history; i++) {
                dx += event.getHistoricalX(i);
                dy += event.getHistoricalY(i);
            }
            try {
                nativeMouseCapture(
                        action,
                        dx,
                        dy,
                        buttons,
                        actionButton,
                        scrollX,
                        scrollY,
                        Float.NaN,
                        Float.NaN,
                        true
                );
            } catch (UnsatisfiedLinkError ignored) {
            }
            return true;
        }
    }

    // ---- Focusable ImeProxyView ----

    private final class ImeProxyView extends View {
        private final SpannableStringBuilder buffer = new SpannableStringBuilder();
        private int lastCursor = 0;

        ImeProxyView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        void resetTextState() {
            buffer.clear();
            lastCursor = 0;
        }

        void syncSurrounding(String text, int start, int end) {
            buffer.replace(0, buffer.length(), text);
            int clampedStart = Math.max(0, Math.min(start, buffer.length()));
            int clampedEnd = Math.max(clampedStart, Math.min(end, buffer.length()));
            Selection.setSelection(buffer, clampedStart, clampedEnd);
            lastCursor = clampedEnd;
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
            outAttrs.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN;
            return new BaseInputConnection(this, true) {
                @Override
                public Editable getEditable() {
                    return buffer;
                }

                @Override
                public boolean commitText(CharSequence text, int newCursorPosition) {
                    if (text != null && text.length() > 0) {
                        try {
                            nativeImeCommitText(text.toString());
                        } catch (UnsatisfiedLinkError ignored) {
                        }
                    }
                    return super.commitText(text, newCursorPosition);
                }

                @Override
                public boolean deleteSurroundingText(int beforeLength, int afterLength) {
                    if (beforeLength > 0 || afterLength > 0) {
                        try {
                            nativeImeDelete(beforeLength, afterLength);
                        } catch (UnsatisfiedLinkError ignored) {
                        }
                    }
                    return super.deleteSurroundingText(beforeLength, afterLength);
                }

                @Override
                public boolean sendKeyEvent(KeyEvent event) {
                    if (event != null) {
                        int action = event.getAction();
                        if (action == KeyEvent.ACTION_DOWN || action == KeyEvent.ACTION_UP) {
                            try {
                                nativeImeKey(event.getKeyCode(), action == KeyEvent.ACTION_DOWN);
                            } catch (UnsatisfiedLinkError ignored) {
                            }
                        }
                    }
                    return super.sendKeyEvent(event);
                }

                @Override
                public boolean performEditorAction(int editorAction) {
                    try {
                        nativeImeAction(editorAction);
                    } catch (UnsatisfiedLinkError ignored) {
                    }
                    return true;
                }

                @Override
                public boolean setSelection(int start, int end) {
                    boolean res = super.setSelection(start, end);
                    int delta = end - lastCursor;
                    lastCursor = end;
                    if (delta != 0) {
                        try {
                            nativeImeMoveCursor(delta);
                        } catch (UnsatisfiedLinkError ignored) {
                        }
                    }
                    return res;
                }
            };
        }
    }
}
