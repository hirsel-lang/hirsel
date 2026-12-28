// Drives `windows-gfx.exe window` on a real desktop. It injects input with SendInput, moves the
// window from outside, and compares every event with what it did. The program works only between
// a command and its `done`, so this side always knows what the program has seen.
#define _WIN32_WINNT 0x0A00
#include <winsock2.h>
#include <windows.h>
#include <dbghelp.h>
#include <io.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define TITLE L"Hirsel window \u00e9"

typedef struct { long long kind, a, b, ms, ns; } Event;

static PROCESS_INFORMATION child;
static SOCKET to_child;
static FILE *from_child;
static Event events[8192];
static int seen, taken, answers;
static long long lost_at = -1, lost;
static char answer[4200][160];
static HWND window;
static const char *part = "start";

static void fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    printf("FAILED %s: ", part);
    vprintf(format, args);
    printf("\n");
    for (int i = taken > 8 ? taken - 8 : 0; i < seen && i < taken + 24; i++)
        printf("  %s event %lld %lld %lld\n", i == taken ? "->" : "  ", events[i].kind, events[i].a, events[i].b);
    fflush(stdout);
    TerminateProcess(child.hProcess, 99);
    ExitProcess(1);
}

static DWORD WINAPI watch(void *limit) {
    Sleep((DWORD)(ULONG_PTR)limit);
    fail("no answer in time");
    return 0;
}

static long long now_ns(void) {
    LARGE_INTEGER count, rate;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&rate);
    return count.QuadPart / rate.QuadPart * 1000000000 + count.QuadPart % rate.QuadPart * 1000000000 / rate.QuadPart;
}

static void start(const char *exe) {
    SECURITY_ATTRIBUTES inherit = {sizeof inherit, NULL, TRUE};
    HANDLE out, mine;
    CreatePipe(&mine, &out, &inherit, 0);
    SetHandleInformation(mine, HANDLE_FLAG_INHERIT, 0);
    WSADATA data;
    WSAStartup(MAKEWORD(2, 2), &data);
    struct sockaddr_in at = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int size = sizeof at;
    SOCKET door = WSASocketW(AF_INET, SOCK_STREAM, 0, NULL, 0, WSA_FLAG_NO_HANDLE_INHERIT);
    if (bind(door, (struct sockaddr *)&at, size) || listen(door, 1) || getsockname(door, (struct sockaddr *)&at, &size))
        fail("socket %d", WSAGetLastError());
    STARTUPINFOA info = {.cb = sizeof info, .dwFlags = STARTF_USESTDHANDLES, .hStdOutput = out, .hStdError = GetStdHandle(STD_ERROR_HANDLE)};
    char line[1024];
    snprintf(line, sizeof line, "\"%s\" window %d", exe, ntohs(at.sin_port));
    if (!CreateProcessA(NULL, line, NULL, NULL, TRUE, 0, NULL, NULL, &info, &child)) fail("CreateProcess %lu", GetLastError());
    CloseHandle(out);
    to_child = accept(door, NULL, NULL);
    closesocket(door);
    from_child = _fdopen(_open_osfhandle((intptr_t)mine, 0), "r");
}

static void send_line(const char *command) {
    char line[256];
    int n = snprintf(line, sizeof line, "%s\n", command);
    if (send(to_child, line, n, 0) != n) fail("the program is gone at `%s`", command);
}

// Collects the answer to one command. Events go to their own list.
static void hear(void) {
    long long before = 0, after = 0;
    answers = 0;
    for (;;) {
        char line[160];
        Event e;
        if (!fgets(line, sizeof line, from_child)) fail("the program ended");
        line[strcspn(line, "\r\n")] = 0;
        if (!strcmp(line, "done")) return;
        if (sscanf(line, "event %lld %lld %lld %lld %lld", &e.kind, &e.a, &e.b, &e.ms, &e.ns) == 5) {
            // Every event is stamped while the program pumps, or as an earlier call made it.
            if (e.ns > after || (seen && e.ns < events[seen - 1].ns)) fail("event at %lld ns, pumped from %lld to %lld", e.ns, before, after);
            if (seen == 8192) fail("too many events");
            events[seen++] = e;
        } else if (sscanf(line, "lost %lld", &lost) == 1) {
            lost_at = seen;
        } else if (sscanf(line, "clock %lld %lld", &before, &after) == 2) {
            if (after > now_ns()) fail("the program's clock is ahead: %lld", after);
        } else {
            if (answers == 4200) fail("too many lines");
            strcpy(answer[answers++], line);
        }
    }
}

static void ask(const char *format, ...) {
    char command[200];
    va_list args;
    va_start(args, format);
    vsnprintf(command, sizeof command, format, args);
    send_line(command);
    hear();
}

static void ask_ok(const char *command) {
    ask("%s", command);
    if (answers) fail("`%s` said `%s`", command, answer[0]);
}

// Lets the program run until WHAT holds, for at most five seconds.
#define UNTIL(what, ...) do { \
    long long limit = now_ns() + 5000000000; \
    while (!(what)) { if (now_ns() > limit) fail(__VA_ARGS__); Sleep(5); ask_ok("pump"); } } while (0)

// Where the pointer is may be reported at any time, so only a test that asks for it sees it.
static int skipped(long long kind) { return kind == 7 || kind == 10; }

static Event expect(long long kind, long long a, long long b) {
    for (;;) {
        UNTIL(taken < seen, "no event, expected %lld %lld %lld", kind, a, b);
        Event e = events[taken];
        if (e.kind == kind && e.a == a && e.b == b) { taken++; return e; }
        if (!skipped(e.kind)) fail("expected event %lld %lld %lld", kind, a, b);
        taken++;
    }
}

static void quiet(void) {
    for (int i = 0; i < 10; i++) { Sleep(10); ask_ok("pump"); }
    for (; taken < seen; taken++)
        if (!skipped(events[taken].kind)) fail("an event that nothing caused");
}

static void drop_events(void) {
    for (int i = 0; i < 30; i++) { Sleep(10); ask_ok("pump"); }
    taken = seen;
}

static void key(WORD scan, DWORD flags) {
    INPUT in = {.type = INPUT_KEYBOARD, .ki = {.wScan = scan, .dwFlags = flags}};
    if (SendInput(1, &in, sizeof in) != 1) fail("SendInput %lu", GetLastError());
}

static void mouse(DWORD flags, LONG x, LONG y, DWORD data) {
    INPUT in = {.type = INPUT_MOUSE, .mi = {.dx = x, .dy = y, .mouseData = data, .dwFlags = flags}};
    if (SendInput(1, &in, sizeof in) != 1) fail("SendInput %lu", GetLastError());
}

#define DOWN KEYEVENTF_SCANCODE
#define UP (KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)
#define EXT KEYEVENTF_EXTENDEDKEY

static void focus(void) {
    // Windows lets a process take the foreground once it has made the last input.
    for (int i = 0; i < 50 && GetForegroundWindow() != window; i++) {
        key(0x64, DOWN);
        key(0x64, UP);
        SetForegroundWindow(window);
        ask_ok("pump");
        Sleep(20);
    }
    if (GetForegroundWindow() != window) fail("the window never came to the front");
}

static void client(int *width, int *height) {
    RECT r;
    GetClientRect(window, &r);
    *width = r.right;
    *height = r.bottom;
}

static void open_window(void) {
    ask_ok("open 640 480");
    window = FindWindowW(NULL, TITLE);
    if (!window) fail("no window with the title");
    int w, h;
    client(&w, &h);
    if (w != 640 || h != 480) fail("the client area is %d by %d", w, h);
    focus();
    drop_events();
}

static void test_open(void) {
    part = "open";
    int from = seen;
    open_window();
    long long width = 0, height = 0, focused = 0;
    for (int i = from; i < seen; i++) {
        if (events[i].kind == 2) width = events[i].a, height = events[i].b;
        if (events[i].kind == 8) focused = events[i].a;
        if (events[i].kind == 9) fail("minimized while opening");
    }
    if (width != 640 || height != 480 || !focused) fail("the events end at %lld by %lld, focus %lld", width, height, focused);
    ask("state");
    char want[80];
    snprintf(want, sizeof want, "state 640 480 %u 2", GetDpiForWindow(window));
    if (strcmp(answer[0], want)) fail("`%s`, expected `%s`", answer[0], want);
    ask("open 100 100");
    if (strcmp(answer[0], "refused")) fail("a second window opened");
}

static struct { unsigned id; POINT at; } display[16];
static int displays;

static void test_displays(void) {
    part = "displays";
    ask("displays");
    int primary = 0;
    for (int i = 0; i < answers; i++) {
        unsigned id, w, h, dpi, rate, first, current, zero;
        int x, y;
        sscanf(answer[i], "row %u %u %u %u %u %u %u %u %u %u", &id, (unsigned *)&x, (unsigned *)&y, &w, &h, &dpi, &rate, &first, &current, &zero);
        if (displays < 16) display[displays].id = id, display[displays++].at = (POINT){x, y};
        if (!first) continue;
        primary++;
        if (x || y || (int)w != GetSystemMetrics(SM_CXSCREEN) || (int)h != GetSystemMetrics(SM_CYSCREEN) || dpi != GetDpiForSystem())
            fail("the primary display is `%s`", answer[i]);
    }
    printf("displays: %d\n", displays);
    if (primary != 1 || answers != GetSystemMetrics(SM_CMONITORS)) fail("%d displays, %d primary", answers, primary);
}

static void test_resize(void) {
    part = "resize";
    RECT r = {0, 0, 801, 333};
    AdjustWindowRectExForDpi(&r, WS_OVERLAPPEDWINDOW, FALSE, WS_EX_APPWINDOW, GetDpiForWindow(window));
    SetWindowPos(window, NULL, 40, 30, r.right - r.left, r.bottom - r.top, SWP_ASYNCWINDOWPOS | SWP_NOZORDER | SWP_NOACTIVATE);
    expect(2, 801, 333);
    quiet();
}

static void test_keys(void) {
    part = "keys";
    long long before = now_ns();
    DWORD tick = GetTickCount();
    key(0x1e, DOWN);
    Event e = expect(3, 0x1e, 1);
    if (e.ns < before || e.ns > now_ns()) fail("stamped %lld, not between %lld and %lld", e.ns, before, now_ns());
    if ((DWORD)e.ms - tick + 32 > GetTickCount() - tick + 64) fail("made at %lld ms, injected at %lu", e.ms, tick);
    expect(5, 'a', 0);
    // A held key repeats its text and not its press.
    key(0x1e, DOWN);
    expect(5, 'a', 0);
    key(0x1e, UP);
    expect(4, 0x1e, 0);
    key(0x36, DOWN);
    expect(3, 0x36, 1);
    key(0x1e, DOWN);
    expect(3, 0x1e, 1);
    expect(5, 'A', 0);
    key(0x1e, UP);
    expect(4, 0x1e, 0);
    key(0x36, UP);
    expect(4, 0x36, 0);
    // The left and the right key, and the arrow and the number pad, differ in the extended bit.
    static const WORD plain[] = {0x1d, 0x2a, 0x48, 0x3b, 0x57};
    for (int i = 0; i < 5; i++) {
        key(plain[i], DOWN);
        expect(3, plain[i], 1);
        key(plain[i], UP);
        // The number pad types a digit while Num Lock is on.
        if (plain[i] == 0x48 && GetKeyState(VK_NUMLOCK) & 1) expect(5, '8', 0);
        expect(4, plain[i], 0);
    }
    static const WORD extended[] = {0x1d, 0x48, 0x4b, 0x53};
    for (int i = 0; i < 4; i++) {
        key(extended[i], DOWN | EXT);
        expect(3, extended[i] | 0x100, 1);
        key(extended[i], UP | EXT);
        expect(4, extended[i] | 0x100, 0);
    }
    // Alt alone would open the window menu and stop the program there.
    key(0x38, DOWN);
    expect(3, 0x38, 1);
    key(0x38, UP);
    expect(4, 0x38, 0);
    key(0x44, DOWN);
    expect(3, 0x44, 1);
    key(0x44, UP);
    expect(4, 0x44, 0);
    // Text without a key, in one unit and in two.
    static const WORD units[] = {0xe9, 0xd83d, 0xde00};
    for (int i = 0; i < 3; i++) {
        key(units[i], KEYEVENTF_UNICODE);
        key(units[i], KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
    expect(5, 0xe9, 0);
    expect(5, 0x1f600, 0);
    quiet();
}

static void put_cursor(int x, int y) {
    POINT at = {x, y};
    ClientToScreen(window, &at);
    SetCursorPos(at.x, at.y);
}

static void last_position(int x, int y) {
    long long limit = now_ns() + 5000000000;
    for (;;) {
        int last = -1;
        for (int i = taken; i < seen; i++) if (events[i].kind == 7) last = i;
        if (last >= 0 && events[last].a == x && events[last].b == y) { taken = last + 1; return; }
        if (now_ns() > limit) fail("the position never became %d %d", x, y);
        Sleep(5);
        ask_ok("pump");
    }
}

static void test_mouse(void) {
    part = "mouse";
    put_cursor(200, 100);
    last_position(200, 100);
    put_cursor(10, 300);
    last_position(10, 300);
    static const DWORD down[] = {MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XDOWN};
    static const DWORD up[] = {MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_XUP, MOUSEEVENTF_XUP};
    static const DWORD data[] = {0, 0, 0, XBUTTON1, XBUTTON2};
    for (int i = 0; i < 5; i++) mouse(down[i], 0, 0, data[i]);
    for (int i = 0; i < 5; i++) mouse(up[i], 0, 0, data[i]);
    for (int i = 0; i < 5; i++) expect(6, i, 1);
    for (int i = 0; i < 5; i++) expect(6, i, 0);
    // A held button keeps the pointer's events coming from outside the window.
    mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0);
    expect(6, 0, 1);
    put_cursor(-15, -20);
    last_position(-15, -20);
    put_cursor(10, 300);
    last_position(10, 300);
    mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0);
    expect(6, 0, 0);
    mouse(MOUSEEVENTF_WHEEL, 0, 0, 120);
    expect(11, 0, 120);
    mouse(MOUSEEVENTF_WHEEL, 0, 0, (DWORD)-30);
    expect(11, 0, -30);
    mouse(MOUSEEVENTF_HWHEEL, 0, 0, 240);
    expect(11, 1, 240);
    quiet();
}

static void test_lock(void) {
    part = "lock";
    put_cursor(33, 44);
    last_position(33, 44);
    POINT home, at;
    GetCursorPos(&home);
    ask_ok("lock 1");
    expect(12, 1, 0);
    int w, h;
    client(&w, &h);
    POINT center = {w / 2, h / 2};
    ClientToScreen(window, &center);
    RECT clip;
    GetClipCursor(&clip);
    if (clip.left != center.x || clip.top != center.y || clip.right != center.x + 1 || clip.bottom != center.y + 1)
        fail("the cursor is held in %ld %ld %ld %ld", clip.left, clip.top, clip.right, clip.bottom);
    drop_events();
    // Motion arrives as it was made, although the cursor cannot move. Acceleration may scale what is injected.
    int accelerated[3] = {0}, plain[3] = {0};
    SystemParametersInfoW(SPI_GETMOUSE, 0, accelerated, 0);
    SystemParametersInfoW(SPI_SETMOUSE, 0, plain, 0);
    static const int motion[][2] = {{7, -3}, {-250, 1}, {0, 90}};
    for (int i = 0; i < 3; i++) mouse(MOUSEEVENTF_MOVE, motion[i][0], motion[i][1], 0);
    UNTIL(seen >= taken + 3, "%d of 3 motions", seen - taken);
    SystemParametersInfoW(SPI_SETMOUSE, 0, accelerated, 0);
    for (int i = 0; i < 3; i++, taken++)
        if (events[taken].kind != 10 || events[taken].a != motion[i][0] || events[taken].b != motion[i][1]) fail("motion %d", i);
    GetCursorPos(&at);
    if (at.x != center.x || at.y != center.y) fail("the cursor left the center");
    ask_ok("lock 0");
    expect(12, 0, 0);
    GetCursorPos(&at);
    GetClipCursor(&clip);
    if (at.x != home.x || at.y != home.y) fail("the cursor came back to %ld %ld", at.x, at.y);
    if (clip.right - clip.left < 2) fail("the cursor is still held");
}

static void test_focus_loss(void) {
    part = "focus loss";
    ask_ok("lock 1");
    key(0x3b, DOWN);
    key(0x3c, DOWN);
    mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0);
    expect(12, 1, 0);
    expect(3, 0x3b, 1);
    expect(3, 0x3c, 1);
    expect(6, 1, 1);
    ShowWindowAsync(window, SW_MINIMIZE);
    int minimized = 0;
    static const int order[][3] = {{4, 0x3b, 0}, {4, 0x3c, 0}, {6, 1, 0}, {12, 0, 0}, {8, 0, 0}};
    for (int i = 0; i < 6; i++) {
        for (;;) {
            UNTIL(taken < seen, "no event after minimizing");
            if (!skipped(events[taken].kind)) break;
            taken++;
        }
        // Windows sends the size and the focus in an order of its own.
        if (events[taken].kind == 9 && events[taken].a == 1 && !minimized) { minimized = 1; taken++; continue; }
        const int *o = order[i - minimized];
        expect(o[0], o[1], o[2]);
    }
    if (!minimized) fail("no event for the minimized window");
    RECT clip;
    GetClipCursor(&clip);
    if (clip.right - clip.left < 2) fail("the cursor is still held");
    // The real releases come after the ones the program was told of, and it hears nothing twice.
    key(0x3b, UP);
    key(0x3c, UP);
    mouse(MOUSEEVENTF_RIGHTUP, 0, 0, 0);
    ask("lock 1");
    if (!answers || strcmp(answer[0], "refused")) fail("a window without focus took the cursor");
    quiet();
    ShowWindowAsync(window, SW_RESTORE);
    int from = seen;
    focus();
    drop_events();
    int restored = 0, focused = 0;
    for (int i = from; i < seen; i++) {
        restored |= events[i].kind == 9 && events[i].a == 0;
        focused |= events[i].kind == 8 && events[i].a == 1;
        if (events[i].kind == 2) fail("a restored window has a new size");
    }
    if (!restored || !focused) fail("restored %d, focused %d", restored, focused);
}

static void test_overflow(void) {
    part = "overflow";
    put_cursor(50, 50);
    drop_events();
    INPUT in[1200];
    memset(in, 0, sizeof in);
    for (int i = 0; i < 1200; i++) {
        // F1 to F8, pressed and released in turn: they make no text.
        in[i].type = INPUT_KEYBOARD;
        in[i].ki.wScan = 0x3b + i / 2 % 8;
        in[i].ki.dwFlags = i % 2 ? UP : DOWN;
    }
    if (SendInput(1200, in, sizeof *in) != 1200) fail("SendInput %lu", GetLastError());
    for (int i = 0; i < 50; i++) { Sleep(20); ask("hold"); }
    // One more event after the loss has to come after it, with nothing in its place.
    lost_at = -1;
    int from = seen;
    ask_ok("pump");
    if (seen != from + 1024 || lost_at != seen || lost != 176) fail("%d events, then %lld lost", seen - from, lost);
    for (int i = 0; i < 1024; i++)
        if (events[from + i].kind != 3 + i % 2 || events[from + i].a != 0x3b + i / 2 % 8) fail("event %d is not the one made then", i);
    taken = seen;
    mouse(MOUSEEVENTF_WHEEL, 0, 0, 5000);
    expect(11, 0, 5000);
}

static DWORD WINAPI send_scale(void *there) {
    DWORD_PTR result;
    return SendMessageTimeoutW(window, WM_DPICHANGED, MAKELONG(144, 144), (LPARAM)there, SMTO_NORMAL, 10000, &result) != 0;
}

// Tells the window of a new scale. Only a send that waits may carry a pointer, so the program
// pumps in the meantime.
static void new_scale(RECT *there) {
    HANDLE sender = CreateThread(NULL, 0, send_scale, there, 0, NULL);
    DWORD sent = 0;
    while (WaitForSingleObject(sender, 5) == WAIT_TIMEOUT) ask_ok("pump");
    GetExitCodeThread(sender, &sent);
    if (!sent) fail("the new scale was not sent");
}

static void test_placement(void) {
    part = "placement";
    MONITORINFO monitor = {.cbSize = sizeof monitor};
    RECT home, r;
    GetWindowRect(window, &home);
    GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &monitor);
    int w = monitor.rcMonitor.right - monitor.rcMonitor.left, h = monitor.rcMonitor.bottom - monitor.rcMonitor.top;
    ask_ok("place 1");
    expect(2, w, h);
    GetWindowRect(window, &r);
    if (memcmp(&r, &monitor.rcMonitor, sizeof r)) fail("borderless covers %ld %ld %ld %ld", r.left, r.top, r.right, r.bottom);
    // A change of scale moves a window in its frame, and leaves one that covers its display.
    // Windows copies the place it suggests from the sender and Wine does not, so both have it.
    RECT *there = VirtualAlloc((void *)0x200000000, sizeof *there, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    RECT suggested = {70, 60, 670, 460};
    if (!there || !VirtualAllocEx(child.hProcess, there, sizeof *there, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)) fail("VirtualAllocEx %lu", GetLastError());
    *there = suggested;
    WriteProcessMemory(child.hProcess, there, &suggested, sizeof suggested, NULL);
    PostMessageW(window, WM_APP, 0, 0);
    new_scale(there);
    quiet();
    GetWindowRect(window, &r);
    if (memcmp(&r, &monitor.rcMonitor, sizeof r)) fail("a new scale shrank the borderless window");
    ask_ok("place 0 0 500 400");
    expect(2, 500, 400);
    GetWindowRect(window, &r);
    if (r.left != home.left || r.top != home.top) fail("the window came back to %ld %ld", r.left, r.top);
    new_scale(there);
    drop_events();
    GetWindowRect(window, &r);
    if (memcmp(&r, &suggested, sizeof r)) fail("a new scale moved the window to %ld %ld %ld %ld", r.left, r.top, r.right, r.bottom);
    // A display by its id takes the window to the middle of its work area.
    for (int i = 0; i < displays; i++) {
        ask("place 0 %u 620 %d", display[i].id, 380 + i);
        if (answers) fail("the display %u was refused", display[i].id);
        expect(2, 620, 380 + i);
        GetWindowRect(window, &r);
        GetMonitorInfoW(MonitorFromPoint(display[i].at, MONITOR_DEFAULTTONEAREST), &monitor);
        RECT work = monitor.rcWork;
        int dx = (r.left - work.left) - (work.right - r.right), dy = (r.top - work.top) - (work.bottom - r.bottom);
        if (abs(dx) > 1 || abs(dy) > 1) fail("the window centred on display %u is at %ld %ld %ld %ld", display[i].id, r.left, r.top, r.right, r.bottom);
    }
    ask("place 0 64 300 300");
    RECT still;
    GetWindowRect(window, &still);
    if (!answers || memcmp(&r, &still, sizeof r)) fail("a display that is not there was accepted");
    // Another mode of the display, when it has one, and the first one back.
    DEVMODEW first = {.dmSize = sizeof first}, mode = {.dmSize = sizeof mode};
    EnumDisplaySettingsW(NULL, ENUM_CURRENT_SETTINGS, &first);
    ask("modes 1");
    unsigned mw = 0, mh = 0, rate = 0;
    for (int i = 0; i < answers; i++) {
        unsigned x, y, z;
        if (sscanf(answer[i], "row %u %u %u", &x, &y, &z) == 3 && x >= 800 && (x != first.dmPelsWidth || y != first.dmPelsHeight)) mw = x, mh = y, rate = z;
    }
    if (!mw) {
        printf("the display has one mode, so no other was set\n");
    } else {
        ask("place 2 0 %u %u %u", mw, mh, rate);
        if (answers) fail("the mode %u by %u was refused", mw, mh);
        drop_events();
        EnumDisplaySettingsW(NULL, ENUM_CURRENT_SETTINGS, &mode);
        GetWindowRect(window, &r);
        if (mode.dmPelsWidth != mw || mode.dmPelsHeight != mh || r.right - r.left != (LONG)mw) fail("the display runs at %lu by %lu", mode.dmPelsWidth, mode.dmPelsHeight);
        ask_ok("place 0 0 500 400");
        drop_events();
        EnumDisplaySettingsW(NULL, ENUM_CURRENT_SETTINGS, &mode);
        if (mode.dmPelsWidth != first.dmPelsWidth || mode.dmPelsHeight != first.dmPelsHeight) fail("the display stayed at %lu by %lu", mode.dmPelsWidth, mode.dmPelsHeight);
    }
    focus();
    drop_events();
}

// The sRGB code of a linear value, from the formula in IEC 61966-2-1.
static int srgb(double c) {
    if (c > 1) c = 1;
    return (int)(255 * (c <= 0.0031308 ? 12.92 * c : 1.055 * pow(c, 1 / 2.4) - 0.055) + 0.5);
}

static void check_pixel(HDC screen, int x, int y, double r, double g, double b) {
    POINT at = {x, y};
    ClientToScreen(window, &at);
    COLORREF c = GetPixel(screen, at.x, at.y);
    if (abs(GetRValue(c) - srgb(r)) > 1 || abs(GetGValue(c) - srgb(g)) > 1 || abs(GetBValue(c) - srgb(b)) > 1)
        fail("pixel %d %d is %d %d %d, expected %d %d %d", x, y, GetRValue(c), GetGValue(c), GetBValue(c), srgb(r), srgb(g), srgb(b));
}

static void check_picture(void) {
    int w, h;
    client(&w, &h);
    Sleep(300);
    HDC screen = GetDC(NULL);
    static const int inside[][2] = {{3, 5}, {60, 20}, {20, 90}};
    for (int i = 0; i < 3; i++)
        check_pixel(screen, inside[i][0], inside[i][1], (2 * inside[i][0] + 1) / 255.0, (2 * inside[i][1] + 1) / 255.0, 0.2);
    // The far corner is blue, and so is what lies past the slanted edge along the top.
    check_pixel(screen, w - 12, h - 12, 0, 0, 1);
    check_pixel(screen, w * 15 / 16 + 3, 1, 0, 0, 1);
    check_pixel(screen, w * 15 / 16 - 6, 1, 1, 3 / 255.0, 0.2);
    ReleaseDC(NULL, screen);
}

static void test_swapchain(int validate) {
    part = "swapchain";
    char show[16];
    snprintf(show, sizeof show, "show %d", validate);
    SetWindowPos(window, HWND_TOPMOST, 30, 30, 0, 0, SWP_ASYNCWINDOWPOS | SWP_NOSIZE);
    put_cursor(-5, -5);
    drop_events();
    ask_ok(show);
    check_picture();
    ask_ok("place 0 0 410 330");
    drop_events();
    ask_ok(show);
    check_picture();
    ask("close");
    if (!answers || strcmp(answer[0], "refused")) fail("a window closed under its surface");
    ask_ok("hide");
}

// Drags the window by its title. The program stays in one call to Windows until the button is up,
// and Windows calls the window procedure from that call. Walks the program's stack through both.
static void test_unwind(void) {
    part = "unwind";
    put_cursor(100, -12);
    drop_events();
    mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0);
    send_line("pump");
    // The program makes its windows on a thread of their own.
    DWORD id = GetWindowThreadProcessId(window, NULL);
    HANDLE owner = OpenThread(THREAD_ALL_ACCESS, FALSE, id);
    if (!owner) fail("OpenThread %lu", GetLastError());
    GUITHREADINFO thread = {.cbSize = sizeof thread};
    for (int i = 0; !(thread.flags & GUI_INMOVESIZE); i++) {
        if (i == 500) fail("the title does not drag the window");
        Sleep(10);
        DWORD said = 0;
        if (PeekNamedPipe((HANDLE)_get_osfhandle(_fileno(from_child)), NULL, 0, NULL, &said, NULL) && said) {
            // It was done before the button reached it.
            hear();
            send_line("pump");
        }
        // Far enough for a drag, which Windows tells from a click by the distance.
        mouse(MOUSEEVENTF_MOVE, i % 2 ? 40 : -40, 0, 0);
        GetGUIThreadInfo(id, &thread);
    }
    if (SuspendThread(owner) == (DWORD)-1) fail("SuspendThread %lu", GetLastError());
    CONTEXT context = {.ContextFlags = CONTEXT_FULL};
    GetThreadContext(owner, &context);
    SymSetOptions(SYMOPT_UNDNAME);
    if (!SymInitialize(child.hProcess, NULL, TRUE)) fail("SymInitialize %lu", GetLastError());
    STACKFRAME64 frame = {.AddrPC = {context.Rip, 0, AddrModeFlat}, .AddrStack = {context.Rsp, 0, AddrModeFlat}, .AddrFrame = {context.Rbp, 0, AddrModeFlat}};
    int turns = 0, mine = 0, frames = 0;
    char trail[4096] = "";
    while (frames < 200 && StackWalk64(IMAGE_FILE_MACHINE_AMD64, child.hProcess, owner, &frame, &context, NULL, SymFunctionTableAccess64, SymGetModuleBase64, NULL)) {
        IMAGEHLP_MODULE64 module = {.SizeOfStruct = sizeof module};
        const char *name = SymGetModuleInfo64(child.hProcess, frame.AddrPC.Offset, &module) ? module.ModuleName : "nowhere";
        int here = strstr(name, "gfx") != NULL;
        if (!frames || here != mine) turns++, snprintf(trail + strlen(trail), sizeof trail - strlen(trail), " %s", name);
        mine = here;
        frames++;
        if (!strcmp(name, "nowhere")) break;
    }
    printf("the stack has %d frames:%s\n", frames, trail);
    ResumeThread(owner);
    CloseHandle(owner);
    // Windows, the window procedure, Windows, and the program that pumps.
    if (turns < 4 || strstr(trail, "nowhere")) fail("the walk stopped early");
    mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0);
    hear();
    drop_events();
}

static void test_close(void) {
    part = "close";
    PostMessageW(window, WM_CLOSE, 0, 0);
    expect(1, 0, 0);
    if (!IsWindow(window)) fail("the window closed by itself");
    // A window that closes minimized leaves nothing for the next one.
    ShowWindowAsync(window, SW_MINIMIZE);
    drop_events();
    ask_ok("close");
    if (IsWindow(window)) fail("the window is still there");
    taken = seen;
    test_open();
    part = "close";
    ask_ok("close");
}

int main(int count, char **args) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CloseHandle(CreateThread(NULL, 0, watch, (void *)(ULONG_PTR)120000, 0, NULL));
    if (count < 2) return 2;
    setvbuf(stdout, NULL, _IONBF, 0);
    int vulkan = count > 2 ? atoi(args[2]) : 0;
    start(args[1]);
    test_open();
    test_displays();
    test_resize();
    test_keys();
    test_mouse();
    test_lock();
    test_focus_loss();
    test_overflow();
    test_placement();
    if (vulkan) test_swapchain(vulkan > 1);
    test_unwind();
    test_close();
    part = "end";
    closesocket(to_child);
    DWORD code = 1;
    WaitForSingleObject(child.hProcess, 20000);
    GetExitCodeProcess(child.hProcess, &code);
    if (code) fail("the program ended with %lu", code);
    printf("ok\n");
    return 0;
}
