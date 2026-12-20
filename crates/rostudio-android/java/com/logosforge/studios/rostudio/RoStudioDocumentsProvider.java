package com.logosforge.studios.rostudio;

import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.provider.DocumentsProvider;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.Locale;

/**
 * Clean-room Android Storage Access Framework (SAF) DocumentsProvider exposing
 * Ro-Studio's app-private projects directory and diagnostic/cache logs with
 * strict canonical-path traversal guards.
 */
public class RoStudioDocumentsProvider extends DocumentsProvider {
    private static final String ROOT_PROJECTS = "projects";
    private static final String ROOT_LOGS = "logs";

    private static final String[] DEFAULT_ROOT_PROJECTION = new String[]{
            Root.COLUMN_ROOT_ID,
            Root.COLUMN_MIME_TYPES,
            Root.COLUMN_FLAGS,
            Root.COLUMN_TITLE,
            Root.COLUMN_SUMMARY,
            Root.COLUMN_DOCUMENT_ID,
            Root.COLUMN_AVAILABLE_BYTES,
    };

    private static final String[] DEFAULT_DOCUMENT_PROJECTION = new String[]{
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_LAST_MODIFIED,
            Document.COLUMN_FLAGS,
            Document.COLUMN_SIZE,
    };

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Cursor queryRoots(String[] projection) throws FileNotFoundException {
        MatrixCursor result = new MatrixCursor(
                projection != null ? projection : DEFAULT_ROOT_PROJECTION
        );

        File projectsDir = getRootDir(ROOT_PROJECTS);
        addRootRow(
                result,
                ROOT_PROJECTS,
                "Ro-Studio Projects",
                "Local places, models, and plugins",
                Root.FLAG_SUPPORTS_CREATE | Root.FLAG_LOCAL_ONLY,
                projectsDir
        );

        File logsDir = getRootDir(ROOT_LOGS);
        addRootRow(
                result,
                ROOT_LOGS,
                "Ro-Studio Logs",
                "Crash reports and runtime logs",
                Root.FLAG_LOCAL_ONLY,
                logsDir
        );

        return result;
    }

    @Override
    public Cursor queryDocument(String documentId, String[] projection) throws FileNotFoundException {
        MatrixCursor result = new MatrixCursor(
                projection != null ? projection : DEFAULT_DOCUMENT_PROJECTION
        );
        File file = resolveDocumentFile(documentId);
        addDocumentRow(result, documentId, file, isReadOnlyDocument(documentId));
        return result;
    }

    @Override
    public Cursor queryChildDocuments(
            String parentDocumentId,
            String[] projection,
            String sortOrder
    ) throws FileNotFoundException {
        MatrixCursor result = new MatrixCursor(
                projection != null ? projection : DEFAULT_DOCUMENT_PROJECTION
        );
        File parent = resolveDocumentFile(parentDocumentId);
        if (!parent.isDirectory()) {
            return result;
        }
        boolean readOnly = isReadOnlyDocument(parentDocumentId);
        File[] children = parent.listFiles();
        if (children != null) {
            for (File child : children) {
                String childId = buildChildDocumentId(parentDocumentId, child.getName());
                addDocumentRow(result, childId, child, readOnly);
            }
        }
        return result;
    }

    @Override
    public ParcelFileDescriptor openDocument(
            String documentId,
            String mode,
            CancellationSignal signal
    ) throws FileNotFoundException {
        File file = resolveDocumentFile(documentId);
        if (isReadOnlyDocument(documentId) && mode != null && mode.contains("w")) {
            throw new SecurityException("Logs root is read-only");
        }
        int accessMode = ParcelFileDescriptor.parseMode(mode);
        return ParcelFileDescriptor.open(file, accessMode);
    }

    @Override
    public String createDocument(
            String parentDocumentId,
            String mimeType,
            String displayName
    ) throws FileNotFoundException {
        if (isReadOnlyDocument(parentDocumentId)) {
            throw new SecurityException("Cannot create files inside read-only logs root");
        }
        if (displayName == null || displayName.trim().isEmpty()
                || displayName.contains("/") || displayName.contains("\\")
                || displayName.equals(".") || displayName.equals("..")) {
            throw new IllegalArgumentException("Invalid document name");
        }
        File parent = resolveDocumentFile(parentDocumentId);
        if (!parent.isDirectory()) {
            throw new FileNotFoundException("Parent is not a directory");
        }
        File target = new File(parent, displayName);
        enforceWithinRoot(extractRootId(parentDocumentId), target);

        boolean created;
        if (Document.MIME_TYPE_DIR.equals(mimeType)) {
            created = target.mkdir();
        } else {
            try {
                created = target.createNewFile();
            } catch (IOException e) {
                throw new FileNotFoundException("Failed to create file: " + e.getMessage());
            }
        }
        if (!created) {
            throw new FileNotFoundException("Document already exists or could not be created");
        }
        return buildChildDocumentId(parentDocumentId, target.getName());
    }

    @Override
    public void deleteDocument(String documentId) throws FileNotFoundException {
        if (isReadOnlyDocument(documentId)) {
            throw new SecurityException("Cannot delete files inside read-only logs root");
        }
        File target = resolveDocumentFile(documentId);
        File root = getRootDir(extractRootId(documentId));
        if (target.equals(root)) {
            throw new SecurityException("Cannot delete root directory");
        }
        if (!deleteRecursive(target)) {
            throw new FileNotFoundException("Failed to delete document");
        }
    }

    @Override
    public String renameDocument(String documentId, String displayName) throws FileNotFoundException {
        if (isReadOnlyDocument(documentId)) {
            throw new SecurityException("Cannot rename files inside read-only logs root");
        }
        if (displayName == null || displayName.trim().isEmpty()
                || displayName.contains("/") || displayName.contains("\\")
                || displayName.equals(".") || displayName.equals("..")) {
            throw new IllegalArgumentException("Invalid display name");
        }
        File source = resolveDocumentFile(documentId);
        File parent = source.getParentFile();
        if (parent == null) {
            throw new FileNotFoundException("Cannot rename root directory");
        }
        File target = new File(parent, displayName);
        String rootId = extractRootId(documentId);
        enforceWithinRoot(rootId, target);
        if (!source.renameTo(target)) {
            throw new FileNotFoundException("Failed to rename document");
        }
        return buildDocumentIdForFile(rootId, target);
    }

    // ---- Helpers & path-traversal protection ----

    private File getRootDir(String rootId) throws FileNotFoundException {
        Context ctx = getContext();
        if (ctx == null) {
            throw new FileNotFoundException("Provider context unavailable");
        }
        File dir;
        if (ROOT_PROJECTS.equals(rootId)) {
            dir = new File(ctx.getFilesDir(), "projects");
        } else if (ROOT_LOGS.equals(rootId)) {
            dir = new File(ctx.getCacheDir(), "logs");
        } else {
            throw new FileNotFoundException("Unknown root: " + rootId);
        }
        if (!dir.exists()) {
            dir.mkdirs();
        }
        return dir;
    }

    private static String extractRootId(String documentId) throws FileNotFoundException {
        if (documentId == null || documentId.isEmpty()) {
            throw new FileNotFoundException("Empty documentId");
        }
        int colon = documentId.indexOf(':');
        return colon >= 0 ? documentId.substring(0, colon) : documentId;
    }

    private static boolean isReadOnlyDocument(String documentId) throws FileNotFoundException {
        return ROOT_LOGS.equals(extractRootId(documentId));
    }

    private File resolveDocumentFile(String documentId) throws FileNotFoundException {
        String rootId = extractRootId(documentId);
        File rootDir = getRootDir(rootId);
        int colon = documentId.indexOf(':');
        String rel = colon >= 0 ? documentId.substring(colon + 1) : "";
        if (rel.isEmpty() || rel.equals("/")) {
            return rootDir;
        }
        while (rel.startsWith("/")) {
            rel = rel.substring(1);
        }
        File candidate = new File(rootDir, rel);
        enforceWithinRoot(rootId, candidate);
        if (!candidate.exists()) {
            throw new FileNotFoundException("Document not found: " + documentId);
        }
        return candidate;
    }

    private void enforceWithinRoot(String rootId, File candidate) throws FileNotFoundException {
        try {
            File rootDir = getRootDir(rootId).getCanonicalFile();
            File resolved = candidate.getCanonicalFile();
            String rootPath = rootDir.getPath();
            String resolvedPath = resolved.getPath();
            if (!resolvedPath.equals(rootPath)
                    && !resolvedPath.startsWith(rootPath + File.separator)) {
                throw new SecurityException("Path traversal blocked outside root " + rootId);
            }
        } catch (IOException e) {
            throw new FileNotFoundException("Failed to canonicalize path: " + e.getMessage());
        }
    }

    private static String buildChildDocumentId(String parentDocumentId, String childName) {
        if (parentDocumentId.endsWith(":")) {
            return parentDocumentId + childName;
        }
        if (!parentDocumentId.contains(":")) {
            return parentDocumentId + ":" + childName;
        }
        return parentDocumentId + "/" + childName;
    }

    private String buildDocumentIdForFile(String rootId, File file) throws FileNotFoundException {
        try {
            String rootPath = getRootDir(rootId).getCanonicalPath();
            String filePath = file.getCanonicalPath();
            if (filePath.equals(rootPath)) {
                return rootId + ":";
            }
            String rel = filePath.substring(rootPath.length() + 1).replace(File.separatorChar, '/');
            return rootId + ":" + rel;
        } catch (IOException e) {
            throw new FileNotFoundException("Unable to build document ID");
        }
    }

    private void addRootRow(
            MatrixCursor cursor,
            String rootId,
            String title,
            String summary,
            int flags,
            File rootDir
    ) {
        MatrixCursor.RowBuilder row = cursor.newRow();
        row.add(Root.COLUMN_ROOT_ID, rootId);
        row.add(Root.COLUMN_MIME_TYPES, "*/*");
        row.add(Root.COLUMN_FLAGS, flags);
        row.add(Root.COLUMN_TITLE, title);
        row.add(Root.COLUMN_SUMMARY, summary);
        row.add(Root.COLUMN_DOCUMENT_ID, rootId + ":");
        row.add(Root.COLUMN_AVAILABLE_BYTES, rootDir.getUsableSpace());
    }

    private void addDocumentRow(MatrixCursor cursor, String docId, File file, boolean readOnly) {
        int flags = 0;
        if (!readOnly) {
            if (file.isDirectory()) {
                flags |= Document.FLAG_DIR_SUPPORTS_CREATE;
            } else {
                flags |= Document.FLAG_SUPPORTS_WRITE;
            }
            flags |= Document.FLAG_SUPPORTS_DELETE | Document.FLAG_SUPPORTS_RENAME;
        }
        MatrixCursor.RowBuilder row = cursor.newRow();
        row.add(Document.COLUMN_DOCUMENT_ID, docId);
        row.add(Document.COLUMN_MIME_TYPE, resolveMimeType(file));
        row.add(Document.COLUMN_DISPLAY_NAME, file.getName());
        row.add(Document.COLUMN_LAST_MODIFIED, file.lastModified());
        row.add(Document.COLUMN_FLAGS, flags);
        row.add(Document.COLUMN_SIZE, file.isDirectory() ? 0L : file.length());
    }

    private static String resolveMimeType(File file) {
        if (file.isDirectory()) {
            return Document.MIME_TYPE_DIR;
        }
        String name = file.getName().toLowerCase(Locale.ROOT);
        int dot = name.lastIndexOf('.');
        if (dot < 0 || dot == name.length() - 1) {
            return "application/octet-stream";
        }
        String ext = name.substring(dot + 1);
        switch (ext) {
            case "rbxl":
            case "rbxm":
                return "application/octet-stream";
            case "rbxlx":
            case "rbxmx":
                return "application/xml";
            case "luau":
            case "lua":
            case "log":
            case "txt":
            case "md":
                return "text/plain";
            case "json":
                return "application/json";
            case "glb":
                return "model/gltf-binary";
            case "gltf":
                return "model/gltf+json";
            case "obj":
                return "text/plain";
            default:
                String mapped = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
                return mapped != null ? mapped : "application/octet-stream";
        }
    }

    private static boolean deleteRecursive(File target) {
        if (target.isDirectory()) {
            File[] children = target.listFiles();
            if (children != null) {
                for (File child : children) {
                    if (!deleteRecursive(child)) {
                        return false;
                    }
                }
            }
        }
        return target.delete();
    }
}
