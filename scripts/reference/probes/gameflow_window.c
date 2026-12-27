/* What Windows sees of the game: its windows, what it does with WM_CLOSE and with the screen saver. gameflow_window.py runs it on the desktop of the game. */
#include <stdio.h>
#include <windows.h>

static BOOL CALLBACK show(HWND w, LPARAM depth) {
    char class[99], text[299];
    DWORD process;
    GetClassNameA(w, class, 99);
    SendMessageTimeoutA(w, WM_GETTEXT, 299, (LPARAM)text, SMTO_ABORTIFHUNG, 2000, 0);
    GetWindowThreadProcessId(w, &process);
    if (IsWindowVisible(w))
        printf("%*swindow class=%s text=[%s] icon=%d\n", (int)depth, "", class, text, GetClassLongPtrA(w, GCLP_HICON) != 0);
    if (!depth) EnumChildWindows(w, show, 2);
    return TRUE;
}

int main(int n, char **a) {
    HWND w = FindWindowA("FR3", 0);
    EnumWindows(show, 0);
    if (n > 1 && !strcmp(a[1], "close")) {
        DWORD_PTR said = 99;
        SendMessageTimeoutA(w, WM_SYSCOMMAND, SC_SCREENSAVE, 0, SMTO_NORMAL, 5000, &said);
        printf("SC_SCREENSAVE answered %d\n", (int)said);
        PostMessageA(w, WM_SYSCOMMAND, SC_CLOSE, 0);
        Sleep(4000);
        printf("after SC_CLOSE the window is %s\n", IsWindow(w) ? "there" : "gone");
    }
    return 0;
}
