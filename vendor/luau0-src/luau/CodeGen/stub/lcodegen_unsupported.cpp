// Clean-room no-JIT stub for 32-bit targets where native Luau CodeGen is unsupported.
// Implements the four C API entry points declared in luacodegen.h.

#include "luacodegen.h"

LUACODEGEN_API int luau_codegen_supported(void)
{
    return 0;
}

LUACODEGEN_API void luau_codegen_create(lua_State* L)
{
    (void)L;
}

LUACODEGEN_API void luau_codegen_compile(lua_State* L, int idx)
{
    (void)L;
    (void)idx;
}

LUACODEGEN_API void luau_codegen_compile_native(lua_State* L, int idx)
{
    (void)L;
    (void)idx;
}
