/*
 * Clean-room open DefDLLProc(opcode, param1, param2) bridge helper for Windows / Wine.
 * License: GPL-3.0-or-later
 *
 * IMPORTANT SECURITY & COMPATIBILITY BOUNDARY:
 * - Implements ONLY documented/open initialization and buffer verification/correction
 *   opcodes for unprotected third-party plugins.
 * - Intentionally does NOT implement or bypass proprietary EVC host challenge-response
 *   authentication (such plugins report `"status": "host_auth_required"`).
 *
 * Build with 32-bit MinGW-w64:
 *   i686-w64-mingw32-gcc -O2 -Wall -Wextra -o winols_bridge.exe tools/winols_bridge/main.c
 */

#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>

typedef DWORD (__stdcall *DefDLLProcFn)(DWORD opcode, void* param1, void* param2);

#pragma pack(push, 1)
typedef struct OpenRomPacket {
    uint32_t version;
    uint32_t data_size;
    HGLOBAL  data_handle;
    uint32_t result_flags;
} OpenRomPacket;
#pragma pack(pop)

enum {
    OP_INFO         = 0x6F,
    OP_VERIFY       = 0x70,
    OP_CORRECT      = 0x71,
    OP_HOST_INIT    = 0x75,
    OP_REGISTER_CB  = 0x77,
    OP_SET_VERSION  = 0x78
};

static int read_entire_file(const char* path, uint8_t** out_buf, size_t* out_len) {
    FILE* f = fopen(path, "rb");
    long sz = 0;
    uint8_t* buf = NULL;
    if (!f) return -1;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return -1; }
    sz = ftell(f);
    if (sz <= 0 || sz > 64L * 1024L * 1024L) { fclose(f); return -1; }
    rewind(f);
    buf = (uint8_t*)malloc((size_t)sz);
    if (!buf) { fclose(f); return -1; }
    if (fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        free(buf);
        fclose(f);
        return -1;
    }
    fclose(f);
    *out_buf = buf;
    *out_len = (size_t)sz;
    return 0;
}

static int write_entire_file(const char* path, const uint8_t* buf, size_t len) {
    FILE* f = fopen(path, "wb");
    if (!f) return -1;
    if (fwrite(buf, 1, len, f) != len) {
        fclose(f);
        return -1;
    }
    fclose(f);
    return 0;
}

static void print_json(const char* status, int ok, int modified, unsigned long code, const char* msg) {
    printf("{\"status\":\"%s\",\"ok\":%s,\"modified\":%s,\"code\":%lu,\"message\":\"%s\"}\n",
           status,
           ok ? "true" : "false",
           modified ? "true" : "false",
           code,
           msg ? msg : "");
}

int main(int argc, char** argv) {
    if (argc < 3) {
        print_json("error", 0, 0, 0, "Usage: winols_bridge --info|--verify|--correct <dll> [rom] [out]");
        return 2;
    }

    const char* mode = argv[1];
    const char* dll_path = argv[2];
    HMODULE mod = LoadLibraryA(dll_path);
    if (!mod) {
        print_json("error", 0, 0, GetLastError(), "LoadLibraryA failed");
        return 1;
    }

    DefDLLProcFn proc = (DefDLLProcFn)GetProcAddress(mod, "_DefDLLProc@12");
    if (!proc) {
        proc = (DefDLLProcFn)GetProcAddress(mod, "DefDLLProc");
    }
    if (!proc) {
        FreeLibrary(mod);
        print_json("error", 0, 0, GetLastError(), "Export _DefDLLProc@12 / DefDLLProc not found");
        return 1;
    }

    /* Open initialization sequence without challenge-response auth spoofing */
    DWORD init_rc = proc(OP_SET_VERSION, (void*)(uintptr_t)1, NULL);
    (void)proc(OP_HOST_INIT, NULL, NULL);

    if (strcmp(mode, "--info") == 0) {
        char info_buf[512];
        memset(info_buf, 0, sizeof(info_buf));
        DWORD info_rc = proc(OP_INFO, info_buf, (void*)(uintptr_t)sizeof(info_buf));
        info_buf[sizeof(info_buf) - 1] = '\0';
        FreeLibrary(mod);
        if (init_rc == (DWORD)-1 || info_rc == (DWORD)-1) {
            print_json("host_auth_required", 0, 0, info_rc, "Plugin requires host authentication");
            return 3;
        }
        print_json("ok", 1, 0, info_rc, info_buf[0] ? info_buf : "Open DefDLLProc plugin loaded");
        return 0;
    }

    int is_correct = (strcmp(mode, "--correct") == 0);
    if ((strcmp(mode, "--verify") != 0 && !is_correct) || argc < (is_correct ? 5 : 4)) {
        FreeLibrary(mod);
        print_json("error", 0, 0, 0, "Invalid mode or missing ROM/output path");
        return 2;
    }

    const char* rom_path = argv[3];
    uint8_t* raw = NULL;
    size_t raw_len = 0;
    if (read_entire_file(rom_path, &raw, &raw_len) != 0) {
        FreeLibrary(mod);
        print_json("error", 0, 0, 0, "Failed to read ROM input");
        return 1;
    }

    HGLOBAL hmem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, raw_len);
    if (!hmem) {
        free(raw);
        FreeLibrary(mod);
        print_json("error", 0, 0, GetLastError(), "GlobalAlloc failed");
        return 1;
    }

    void* locked = GlobalLock(hmem);
    if (!locked) {
        GlobalFree(hmem);
        free(raw);
        FreeLibrary(mod);
        print_json("error", 0, 0, GetLastError(), "GlobalLock failed");
        return 1;
    }
    memcpy(locked, raw, raw_len);
    GlobalUnlock(hmem);

    OpenRomPacket pkt;
    memset(&pkt, 0, sizeof(pkt));
    pkt.version = 1;
    pkt.data_size = (uint32_t)raw_len;
    pkt.data_handle = hmem;

    DWORD rc = proc(is_correct ? OP_CORRECT : OP_VERIFY, &pkt, NULL);

    void* after_ptr = GlobalLock(hmem);
    int modified = 0;
    int write_err = 0;
    if (after_ptr) {
        modified = (memcmp(after_ptr, raw, raw_len) != 0);
        if (is_correct && modified && write_entire_file(argv[4], (const uint8_t*)after_ptr, raw_len) != 0) {
            write_err = 1;
        }
        GlobalUnlock(hmem);
    }

    GlobalFree(hmem);
    free(raw);
    FreeLibrary(mod);

    if (write_err) {
        print_json("error", 0, 0, rc, "Failed to write repaired output ROM");
        return 1;
    }
    if (rc == (DWORD)-1 || rc == 0x80000001u) {
        print_json("host_auth_required", 0, 0, rc, "Plugin rejected call (official host auth or manual verification required)");
        return 3;
    }
    if (is_correct) {
        print_json("ok", 1, modified, rc, modified ? "Checksum bytes updated by open bridge" : "No changes written by plugin");
    } else {
        int ok = (rc == 1 || rc == 0);
        print_json(ok ? "ok" : "stale", ok, 0, rc, ok ? "Verify completed" : "Plugin reported invalid or unrecognized checksum");
    }
    return 0;
}
#else
int main(int argc, char** argv) {
    (void)argc;
    (void)argv;
    printf("{\"status\":\"error\",\"ok\":false,\"modified\":false,\"code\":0,\"message\":\"Build winols_bridge on Windows/MinGW (i686-w64-mingw32-gcc) to execute 32-bit DLLs.\"}\n");
    return 1;
}
#endif
