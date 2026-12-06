/* Throwaway: can we get a real 320x170 GLES2 window on the CPZ via X11(Xwayland)?
 * Override-redirect window => no decorations, no WM interference.
 *   gcc -O2 -o xgles xgles.c -l:libX11.so.6 -l:libEGL.so.1 -l:libGLESv2.so.2 -lm
 *   DISPLAY=:1 ./xgles
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>

typedef void *EGLDisplay, *EGLConfig, *EGLSurface, *EGLContext, *EGLNativeDisplayType,
    *EGLNativeWindowType;
typedef int EGLint, EGLBoolean;
typedef unsigned int GLenum, GLuint, GLint, GLbitfield, GLsizei;
typedef float GLfloat;
typedef unsigned char GLubyte;

extern EGLDisplay eglGetDisplay(EGLNativeDisplayType);
extern EGLBoolean eglInitialize(EGLDisplay, EGLint *, EGLint *);
extern EGLBoolean eglChooseConfig(EGLDisplay, const EGLint *, EGLConfig *, EGLint, EGLint *);
extern EGLSurface eglCreateWindowSurface(EGLDisplay, EGLConfig, EGLNativeWindowType, const EGLint *);
extern EGLContext eglCreateContext(EGLDisplay, EGLConfig, EGLContext, const EGLint *);
extern EGLBoolean eglMakeCurrent(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
extern EGLBoolean eglSwapBuffers(EGLDisplay, EGLSurface);
extern EGLint eglGetError(void);
extern const char *eglQueryString(EGLDisplay, EGLint);

extern const GLubyte *glGetString(GLenum);
extern void glViewport(GLint, GLint, GLsizei, GLsizei);
extern void glClearColor(GLfloat, GLfloat, GLfloat, GLfloat);
extern void glClear(GLbitfield);
extern void glFinish(void);
extern void glReadPixels(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void *);

#define EGL_SURFACE_TYPE 0x3033
#define EGL_WINDOW_BIT 0x0004
#define EGL_RED_SIZE 0x3024
#define EGL_BLUE_SIZE 0x3022
#define EGL_RENDERABLE_TYPE 0x3040
#define EGL_OPENGL_ES2_BIT 0x0004
#define EGL_CONTEXT_CLIENT_VERSION 0x3098
#define EGL_NONE 0x3038

#define GL_VENDOR 0x1F00
#define GL_RENDERER 0x1F01
#define GL_VERSION 0x1F02
#define GL_COLOR_BUFFER_BIT 0x4000
#define GL_RGBA 0x1908
#define GL_UNSIGNED_BYTE 0x1401

static double now(void) {
    struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec * 1e-9;
}

int main(int argc, char **argv) {
    int W = 320, H = 170;
    Display *dpy = XOpenDisplay(NULL);
    if (!dpy) { fprintf(stderr, "XOpenDisplay failed\n"); return 1; }
    int scr = DefaultScreen(dpy);
    Window root = RootWindow(dpy, scr);

    XSetWindowAttributes swa;
    memset(&swa, 0, sizeof swa);
    swa.override_redirect = True;
    swa.background_pixel = BlackPixel(dpy, scr);
    swa.event_mask = ExposureMask;
    Window win = XCreateWindow(dpy, root, 0, 0, W, H, 0, CopyFromParent, InputOutput,
                               CopyFromParent, CWOverrideRedirect | CWBackPixel | CWEventMask,
                               &swa);
    XStoreName(dpy, win, "cpzcat-probe");
    XMapWindow(dpy, win);
    XFlush(dpy);
    printf("X11 window mapped (override-redirect) %dx%d\n", W, H);

    EGLDisplay edpy = eglGetDisplay((EGLNativeDisplayType)dpy);
    EGLint maj, min;
    if (!edpy || !eglInitialize(edpy, &maj, &min)) {
        fprintf(stderr, "eglInitialize failed 0x%x\n", eglGetError());
        return 1;
    }
    printf("EGL %d.%d vendor=%s\n", maj, min, eglQueryString(edpy, 0x3053));
    EGLint cfgattr[] = {EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RED_SIZE, 8, EGL_BLUE_SIZE, 8,
                        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE};
    EGLConfig cfg; EGLint n = 0;
    if (!eglChooseConfig(edpy, cfgattr, &cfg, 1, &n) || n < 1) {
        fprintf(stderr, "no EGL config (err 0x%x)\n", eglGetError());
        return 1;
    }
    EGLSurface surf = eglCreateWindowSurface(edpy, cfg, (EGLNativeWindowType)win, NULL);
    EGLint ctxattr[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext ctx = eglCreateContext(edpy, cfg, NULL, ctxattr);
    if (!surf || !ctx || !eglMakeCurrent(edpy, surf, surf, ctx)) {
        fprintf(stderr, "surface/context failed: surf=%p ctx=%p err=0x%x\n", surf, ctx, eglGetError());
        return 1;
    }
    printf("GL renderer: %s | %s\n", glGetString(GL_RENDERER), glGetString(GL_VERSION));

    glViewport(0, 0, W, H);
    int N = 120;
    double t0 = now();
    for (int i = 0; i < N; i++) {
        glClearColor(0.06f + 0.2f * (i % 2), 0.09f, 0.16f, 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        eglSwapBuffers(edpy, surf);
    }
    glFinish();
    double t1 = now();
    unsigned char px[4] = {0, 0, 0, 0};
    glReadPixels(80, 80, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, px);
    printf("swap: %.1f fps  (%.2f ms/frame), pixel=%d,%d,%d\n",
           N / (t1 - t0), 1000 * (t1 - t0) / N, px[0], px[1], px[2]);
    int secs = argc > 1 ? atoi(argv[1]) : 0;
    if (secs) sleep(secs);
    return 0;
}
