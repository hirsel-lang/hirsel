// Times each message of the window of a running tools/windows_gfx program, on the window's own
// thread, while real pointer and key input reaches it. Built with -DHOOK it is the library that
// Windows loads into that program.
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { Most = 60000, Calls = 20000 };
typedef struct { LONG count, batch; struct { UINT message; LONG ticks; } each[Most]; } Log;
static const WCHAR Name[] = L"Local\\hirsel-window-cost";

#ifdef HOOK
static WNDPROC inner;
static Log *all;
static int depth;

static LRESULT CALLBACK timed(HWND h, UINT m, WPARAM w, LPARAM l) {
    LARGE_INTEGER a, b;
    if (m == WM_APP + 1) {
        QueryPerformanceCounter(&a);
        for (int i = 0; i < Calls; i++) CallWindowProcW(inner, h, WM_MOUSEMOVE, 0, MAKELPARAM(i % 600, i % 400));
        QueryPerformanceCounter(&b);
        all->batch = (LONG)(b.QuadPart - a.QuadPart);
        return 0;
    }
    depth++;
    QueryPerformanceCounter(&a);
    LRESULT r = CallWindowProcW(inner, h, m, w, l);
    QueryPerformanceCounter(&b);
    if (!--depth && all->count < Most) {
        all->each[all->count].message = m;
        all->each[all->count++].ticks = (LONG)(b.QuadPart - a.QuadPart);
    }
    return r;
}

__declspec(dllexport) LRESULT CALLBACK enter(int code, WPARAM w, LPARAM l) {
    MSG *m = (MSG *)l;
    if (code >= 0 && w == PM_REMOVE && m->message == WM_APP && !inner) {
        HANDLE map = OpenFileMappingW(FILE_MAP_WRITE, FALSE, Name);
        all = map ? MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, sizeof *all) : NULL;
        if (all) inner = (WNDPROC)SetWindowLongPtrW(m->hwnd, GWLP_WNDPROC, (LONG_PTR)timed);
    }
    return CallNextHookEx(NULL, code, w, l);
}
#else
static HANDLE from;
static SOCKET to;
static HWND window;

static void fail(const char *why) {
    printf("FAIL %s, error %lu\n", why, GetLastError());
    ExitProcess(1);
}

// One command, and its answer up to the line `done`.
static void ask(const char *command) {
    static char text[1 << 16];
    DWORD n;
    if (send(to, command, (int)strlen(command), 0) < 0) fail("the program is gone");
    for (size_t size = 0;;) {
        if (!ReadFile(from, text + size, (DWORD)(sizeof text - 1 - size), &n, NULL) || !n) fail("no answer");
        size += n;
        text[size] = 0;
        if (size >= 5 && !strcmp(text + size - 5, "done\n")) return;
        if (size > sizeof text / 2) { memmove(text, text + size - 8, 9); size = 8; }
    }
}

static void move(int x) {
    INPUT in = {.type = INPUT_MOUSE, .mi = {.dx = x, .dwFlags = MOUSEEVENTF_MOVE}};
    if (SendInput(1, &in, sizeof in) != 1) fail("SendInput");
}

static void key(DWORD flags) {
    INPUT in = {.type = INPUT_KEYBOARD, .ki = {.wScan = 0x64, .dwFlags = KEYEVENTF_SCANCODE | flags}};
    if (SendInput(1, &in, sizeof in) != 1) fail("SendInput");
}

static int order(const void *a, const void *b) { return *(const LONG *)a - *(const LONG *)b; }

int main(int argc, char **argv) {
    static LONG ticks[Most];
    SECURITY_ATTRIBUTES open = {sizeof open, NULL, TRUE};
    HANDLE out = NULL;
    LARGE_INTEGER rate;
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc != 4) fail("usage: window_cost PROGRAM HOOK_LIBRARY MEDIAN_LIMIT_US");
    QueryPerformanceFrequency(&rate);
    HANDLE map = CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, sizeof(Log), Name);
    Log *all = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, sizeof *all);
    if (!all || !CreatePipe(&from, &out, &open, 0)) fail("setup");
    SetHandleInformation(from, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOA start = {.cb = sizeof start, .dwFlags = STARTF_USESTDHANDLES, .hStdOutput = out, .hStdError = out};
    PROCESS_INFORMATION child;
    WSADATA data;
    WSAStartup(MAKEWORD(2, 2), &data);
    struct sockaddr_in at = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int size = sizeof at;
    SOCKET door = WSASocketW(AF_INET, SOCK_STREAM, 0, NULL, 0, WSA_FLAG_NO_HANDLE_INHERIT);
    if (bind(door, (struct sockaddr *)&at, size) || listen(door, 1) || getsockname(door, (struct sockaddr *)&at, &size))
        fail("no socket");
    char line[1024];
    snprintf(line, sizeof line, "\"%s\" window %d", argv[1], ntohs(at.sin_port));
    if (!CreateProcessA(NULL, line, NULL, NULL, TRUE, 0, NULL, NULL, &start, &child)) fail("the program does not start");
    CloseHandle(out);
    to = accept(door, NULL, NULL);
    ask("open 640 480\n");
    window = FindWindowW(L"hirsel.window", NULL);
    if (!window) fail("no window");
    HMODULE library = LoadLibraryA(argv[2]);
    HOOKPROC enter = library ? (HOOKPROC)(void *)GetProcAddress(library, "enter") : NULL;
    HHOOK hook = enter ? SetWindowsHookExW(WH_GETMESSAGE, enter, library, GetWindowThreadProcessId(window, NULL)) : NULL;
    if (!hook) fail("no hook");
    for (int i = 0; i < 50 && GetForegroundWindow() != window; i++) {
        key(0);
        key(KEYEVENTF_KEYUP);
        SetForegroundWindow(window);
        ask("pump\n");
        Sleep(20);
    }
    if (GetForegroundWindow() != window) fail("the window never came to the front");
    RECT r;
    GetWindowRect(window, &r);
    SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    PostMessageW(window, WM_APP, 0, 0);
    ask("pump\n");
    for (int i = 0; i < 3000; i++) {
        move(i % 64 < 32 ? 3 : -3);
        if (i % 4 == 3) {
            key(i % 8 == 3 ? 0 : KEYEVENTF_KEYUP);
            ask("pump\n");
        }
    }
    PostMessageW(window, WM_APP + 1, 0, 0);
    ask("pump\n");
    ask("close\n");
    UnhookWindowsHookEx(hook);
    closesocket(to);
    if (WaitForSingleObject(child.hProcess, 5000)) fail("the program does not end");
    double us = 1e6 / (double)rate.QuadPart, limit = atof(argv[3]);
    int bad = 0;
    struct { UINT message; const char *name; } kinds[] = {
        {WM_INPUT, "raw motion"}, {WM_MOUSEMOVE, "pointer position"}, {WM_KEYDOWN, "key down"},
        {WM_KEYUP, "key up"}, {WM_SETCURSOR, "cursor shape"}, {WM_NCHITTEST, "hit test, no decision"},
    };
    for (int k = 0; k < 6; k++) {
        int n = 0;
        for (LONG i = 0; i < all->count; i++)
            if (all->each[i].message == kinds[k].message) ticks[n++] = all->each[i].ticks;
        qsort(ticks, n, sizeof *ticks, order);
        double median = n ? ticks[n / 2] * us : 0;
        printf("%-22s n=%d median=%.2f us p99=%.2f us\n", kinds[k].name, n, median, n ? ticks[n * 99 / 100] * us : 0);
        if (k < 4 && (n < 200 || median > limit)) bad++;
    }
    double mean = all->batch * us / Calls;
    printf("pointer position, %d in a row, mean=%.2f us\n", Calls, mean);
    if (!all->batch || mean > limit) bad++;
    printf("%s median limit %.2f us\n", bad ? "FAIL" : "PASS", limit);
    return bad != 0;
}
#endif
