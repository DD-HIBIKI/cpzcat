/* Throwaway probe: what GLES/EGL does the CPZ's VC4 actually give us, and how
 * fast is it at 320x170?  Builds without dev headers (prototypes declared here).
 *
 *   gcc -O2 -o glesprobe glesprobe.c -l:libEGL.so.1 -l:libGLESv2.so.2 -lm
 *   EGL_PLATFORM=surfaceless ./glesprobe
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <math.h>

typedef void *EGLDisplay, *EGLConfig, *EGLSurface, *EGLContext;
typedef int EGLint, EGLBoolean;
typedef unsigned int GLenum, GLuint, GLint, GLbitfield, GLsizei;
typedef float GLfloat;
typedef char GLchar;
typedef unsigned char GLubyte;
typedef unsigned short GLushort;

/* --- EGL --- */
extern EGLDisplay eglGetDisplay(void *);
extern EGLDisplay eglGetPlatformDisplayEXT(unsigned, void *, const EGLint *);
extern EGLBoolean eglInitialize(EGLDisplay, EGLint *, EGLint *);
extern EGLBoolean eglChooseConfig(EGLDisplay, const EGLint *, EGLConfig *, EGLint, EGLint *);
extern EGLSurface eglCreatePbufferSurface(EGLDisplay, EGLConfig, const EGLint *);
extern EGLContext eglCreateContext(EGLDisplay, EGLConfig, EGLContext, const EGLint *);
extern EGLBoolean eglMakeCurrent(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
extern const char *eglQueryString(EGLDisplay, EGLint);
extern EGLint eglGetError(void);
extern void *eglGetProcAddress(const char *);

/* --- GLES2 --- */
extern const GLubyte *glGetString(GLenum);
extern void glViewport(GLint, GLint, GLsizei, GLsizei);
extern void glClearColor(GLfloat, GLfloat, GLfloat, GLfloat);
extern void glClear(GLbitfield);
extern GLuint glCreateShader(GLenum);
extern void glShaderSource(GLuint, GLsizei, const GLchar *const *, const GLint *);
extern void glCompileShader(GLuint);
extern void glGetShaderiv(GLuint, GLenum, GLint *);
extern void glGetShaderInfoLog(GLuint, GLsizei, GLsizei *, GLchar *);
extern GLuint glCreateProgram(void);
extern void glAttachShader(GLuint, GLuint);
extern void glLinkProgram(GLuint);
extern void glGetProgramiv(GLuint, GLenum, GLint *);
extern void glGetProgramInfoLog(GLuint, GLsizei, GLsizei *, GLchar *);
extern void glUseProgram(GLuint);
extern GLint glGetAttribLocation(GLuint, const GLchar *);
extern GLint glGetUniformLocation(GLuint, const GLchar *);
extern void glUniform1f(GLint, GLfloat);
extern void glUniform1i(GLint, GLint);
extern void glEnableVertexAttribArray(GLuint);
extern void glVertexAttribPointer(GLuint, GLint, GLenum, GLubyte, GLsizei, const void *);
extern void glGenBuffers(GLsizei, GLuint *);
extern void glBindBuffer(GLenum, GLuint);
extern void glBufferData(GLenum, long, const void *, GLenum);
extern void glGenTextures(GLsizei, GLuint *);
extern void glBindTexture(GLenum, GLuint);
extern void glTexImage2D(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, const void *);
extern void glTexParameteri(GLenum, GLenum, GLint);
extern void glActiveTexture(GLenum);
extern void glDrawArrays(GLenum, GLint, GLsizei);
extern void glDrawElements(GLenum, GLsizei, GLenum, const void *);
extern void glFinish(void);
extern GLenum glGetError(void);
extern void glDisableVertexAttribArray(GLuint);

#define EGL_PLATFORM_SURFACELESS_MESA 0x31DD
#define EGL_SURFACE_TYPE 0x3033
#define EGL_PBUFFER_BIT 0x0001
#define EGL_RED_SIZE 0x3024
#define EGL_BLUE_SIZE 0x3022
#define EGL_RENDERABLE_TYPE 0x3040
#define EGL_OPENGL_ES2_BIT 0x0004
#define EGL_WIDTH 0x3057
#define EGL_HEIGHT 0x3056
#define EGL_CONTEXT_CLIENT_VERSION 0x3098
#define EGL_EXTENSIONS 0x3055
#define EGL_VENDOR 0x3053
#define EGL_VERSION 0x3054

#define GL_VENDOR 0x1F00
#define GL_RENDERER 0x1F01
#define GL_VERSION 0x1F02
#define GL_SHADING_LANGUAGE_VERSION 0x8B8C
#define GL_EXTENSIONS 0x1F03
#define GL_COLOR_BUFFER_BIT 0x4000
#define GL_TRIANGLES 0x0004
#define GL_FLOAT 0x1406
#define GL_COMPILE_STATUS 0x8B81
#define GL_LINK_STATUS 0x8B82
#define GL_TEXTURE_2D 0x0DE1
#define GL_RGBA 0x1908
#define GL_UNSIGNED_BYTE 0x1401
#define GL_TEXTURE_MIN_FILTER 0x2801
#define GL_TEXTURE_MAG_FILTER 0x2800
#define GL_LINEAR 0x2601
#define GL_CLAMP_TO_EDGE 0x812F
#define GL_ARRAY_BUFFER 0x8892
#define GL_STATIC_DRAW 0x88E4
#define GL_ELEMENT_ARRAY_BUFFER 0x8893
#define GL_UNSIGNED_SHORT 0x1403

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec * 1e-9;
}

static GLuint shader(GLenum type, const char *src) {
    GLuint s = glCreateShader(type);
    glShaderSource(s, 1, &src, NULL);
    glCompileShader(s);
    GLint ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[1024] = {0};
        glGetShaderInfoLog(s, sizeof log, NULL, log);
        fprintf(stderr, "shader compile failed: %s\n", log);
        exit(2);
    }
    return s;
}

#define W 320
#define H 170

int main(void) {
    EGLDisplay dpy;
    const char *plat = getenv("EGL_PLATFORM");
    if (plat && !strcmp(plat, "surfaceless")) {
        EGLDisplay (*getpd)(unsigned, void *, const EGLint *) =
            (EGLDisplay(*)(unsigned, void *, const EGLint *))eglGetProcAddress("eglGetPlatformDisplayEXT");
        dpy = getpd ? getpd(EGL_PLATFORM_SURFACELESS_MESA, NULL, NULL) : eglGetDisplay(NULL);
    } else {
        dpy = eglGetDisplay(NULL);
    }
    EGLint maj, min;
    if (!dpy || !eglInitialize(dpy, &maj, &min)) {
        fprintf(stderr, "eglInitialize failed (err %x)\n", eglGetError());
        return 1;
    }
    printf("EGL  vendor : %s\nEGL  version: %s\n", eglQueryString(dpy, EGL_VENDOR),
           eglQueryString(dpy, EGL_VERSION));

    EGLint cfgattr[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT,
                        EGL_RED_SIZE, 8, EGL_BLUE_SIZE, 8,
                        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, 0x3038};
    EGLConfig cfg;
    EGLint n = 0;
    if (!eglChooseConfig(dpy, cfgattr, &cfg, 1, &n) || n < 1) {
        fprintf(stderr, "no config (err %x)\n", eglGetError());
        return 1;
    }
    EGLint pb[] = {EGL_WIDTH, W, EGL_HEIGHT, H, 0x3038};
    EGLSurface surf = eglCreatePbufferSurface(dpy, cfg, pb);
    EGLint ctxattr[] = {EGL_CONTEXT_CLIENT_VERSION, 2, 0x3038};
    EGLContext ctx = eglCreateContext(dpy, cfg, NULL, ctxattr);
    if (!eglMakeCurrent(dpy, surf, surf, ctx)) {
        fprintf(stderr, "makeCurrent failed (err %x)\n", eglGetError());
        return 1;
    }

    printf("GL   vendor : %s\nGL   renderer: %s\nGL   version: %s\nGLSL       : %s\n",
           glGetString(GL_VENDOR), glGetString(GL_RENDERER), glGetString(GL_VERSION),
           glGetString(GL_SHADING_LANGUAGE_VERSION));

    const char *vs =
        "attribute vec2 aPos; attribute vec2 aUV; uniform float uT;\n"
        "varying vec2 vUV; varying float vT;\n"
        "void main(){ vUV=aUV; vT=uT; gl_Position=vec4(aPos,0.0,1.0); }\n";
    const char *fs =
        "precision mediump float; varying vec2 vUV; varying float vT;\n"
        "uniform sampler2D uTex;\n"
        "void main(){ vec4 c=texture2D(uTex, vUV+vT*0.01);\n"
        "  gl_FragColor=vec4(c.rgb*0.9+0.05,1.0); }\n";
    GLuint p = glCreateProgram();
    glAttachShader(p, shader(0x8B31, vs));
    glAttachShader(p, shader(0x8B30, fs));
    glLinkProgram(p);
    GLint ok = 0;
    glGetProgramiv(p, GL_LINK_STATUS, &ok);
    if (!ok) { char log[1024] = {0}; glGetProgramInfoLog(p, sizeof log, NULL, log);
               fprintf(stderr, "link failed: %s\n", log); return 2; }
    glUseProgram(p);
    GLint aPos = glGetAttribLocation(p, "aPos");
    GLint aUV = glGetAttribLocation(p, "aUV");
    GLint uT = glGetUniformLocation(p, "uT");
    GLint uTex = glGetUniformLocation(p, "uTex");

    unsigned char tex[256 * 256 * 4];
    for (int i = 0; i < 256 * 256; i++) {
        tex[i * 4 + 0] = (unsigned char)(i % 251);
        tex[i * 4 + 1] = (unsigned char)((i / 7) % 253);
        tex[i * 4 + 2] = (unsigned char)((i / 13) % 241);
        tex[i * 4 + 3] = 255;
    }
    GLuint tid;
    glGenTextures(1, &tid);
    glBindTexture(GL_TEXTURE_2D, tid);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, 256, 256, 0, GL_RGBA, GL_UNSIGNED_BYTE, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glActiveTexture(0x84C0);
    glUniform1i(uTex, 0);

    /* A: full-screen textured quad, N draws  -> fill rate at 320x170 */
    GLfloat quad[] = {-1, -1, 0, 0,  1, -1, 1, 0,  1, 1, 1, 1,  -1, 1, 0, 1};
    GLuint qv;
    glGenBuffers(1, &qv);
    glBindBuffer(GL_ARRAY_BUFFER, qv);
    glBufferData(GL_ARRAY_BUFFER, sizeof quad, quad, GL_STATIC_DRAW);
    glEnableVertexAttribArray(aPos);
    glVertexAttribPointer(aPos, 2, GL_FLOAT, 0, 16, (void *)0);
    glEnableVertexAttribArray(aUV);
    glVertexAttribPointer(aUV, 2, GL_FLOAT, 0, 16, (void *)8);

    glViewport(0, 0, W, H);
    glClearColor(0.02f, 0.02f, 0.03f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    printf("err before draw: 0x%x\n", glGetError());
    int N = 300;
    glUniform1f(uT, 0.0f);
    glDrawArrays(GL_TRIANGLES, 0, 6);
    glFinish();
    unsigned char px[4] = {0, 0, 0, 0};
    extern void glReadPixels(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void *);
    glReadPixels(W / 2, H / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, px);
    printf("center pixel: %d %d %d %d (must be non-zero => draws are real)\n",
           px[0], px[1], px[2], px[3]);

    glFinish();
    double t0 = now();
    for (int i = 0; i < N; i++) {
        glUniform1f(uT, (float)i);
        glDrawArrays(GL_TRIANGLES, 0, 6);
    }
    glFinish();
    double t1 = now();
    double fps = N / (t1 - t0);
    printf("fill : %6.1f full-screen frames/s  (%.1f Mpix/s, %.2f ms/frame)\n",
           fps, fps * W * H / 1e6, 1000.0 * (t1 - t0) / N);

    /* B: 4096 small triangles per draw, N draws -> vertex throughput */
    {
        int G = 64, verts = G * G * 6;
        GLfloat *v = malloc(verts * 2 * sizeof(GLfloat));
        for (int y = 0; y < G; y++)
            for (int x = 0; x < G; x++) {
                float fx = -1.0f + 2.0f * x / G, fy = -1.0f + 2.0f * y / G;
                float s = 2.0f / G * 0.9f;
                GLfloat *p2 = v + ((y * G + x) * 6) * 2;
                GLfloat tri[6] = {fx, fy, fx + s, fy, fx, fy + s};
                memcpy(p2, tri, sizeof tri);
                GLfloat tri2[6] = {fx + s, fy, fx + s, fy + s, fx, fy + s};
                memcpy(p2 + 6, tri2, sizeof tri2);
            }
        GLuint vb;
        glGenBuffers(1, &vb);
        glBindBuffer(GL_ARRAY_BUFFER, vb);
        glBufferData(GL_ARRAY_BUFFER, (long)verts * 2 * sizeof(GLfloat), v, GL_STATIC_DRAW);
        glEnableVertexAttribArray(aPos);
        glVertexAttribPointer(aPos, 2, GL_FLOAT, 0, 8, (void *)0);
        glDisableVertexAttribArray(aUV);

        int M = 100;
        glFinish();
        double t2 = now();
        for (int i = 0; i < M; i++) glDrawArrays(GL_TRIANGLES, 0, verts);
        glFinish();
        double t3 = now();
        double tris = (double)M * verts / 3;
        printf("geom : %6.1f Mtri/s  (%d small tris x %d draws in %.1f ms)\n",
               tris / (t3 - t2) / 1e6, verts / 3, M, 1000 * (t3 - t2));
    }
    return 0;
}
