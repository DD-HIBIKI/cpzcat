/* Throwaway demo: is real 3D viable on the CPZ's VC4 at 320x170?
 * Procedural low-poly toon cat (no assets), rendered offscreen through EGL/GLES2,
 * screenshotted with glReadPixels and timed.
 *
 *   gcc -O2 -o cat3d cat3d.c -l:libEGL.so.1 -l:libGLESv2.so.2 -lm
 *   EGL_PLATFORM=surfaceless ./cat3d cat3d.ppm
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>

typedef void *EGLDisplay, *EGLConfig, *EGLSurface, *EGLContext;
typedef int EGLint, EGLBoolean;
typedef unsigned int GLenum, GLuint, GLint, GLbitfield, GLsizei;
typedef float GLfloat;
typedef char GLchar;
typedef unsigned char GLubyte, GLboolean;

extern EGLDisplay eglGetDisplay(void *);
extern EGLDisplay eglGetPlatformDisplayEXT(unsigned, void *, const EGLint *);
extern EGLBoolean eglInitialize(EGLDisplay, EGLint *, EGLint *);
extern EGLBoolean eglChooseConfig(EGLDisplay, const EGLint *, EGLConfig *, EGLint, EGLint *);
extern EGLSurface eglCreatePbufferSurface(EGLDisplay, EGLConfig, const EGLint *);
extern EGLContext eglCreateContext(EGLDisplay, EGLConfig, EGLContext, const EGLint *);
extern EGLBoolean eglMakeCurrent(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
extern EGLint eglGetError(void);
extern void *eglGetProcAddress(const char *);

extern const GLubyte *glGetString(GLenum);
extern void glViewport(GLint, GLint, GLsizei, GLsizei);
extern void glClearColor(GLfloat, GLfloat, GLfloat, GLfloat);
extern void glClear(GLbitfield);
extern void glEnable(GLenum);
extern void glDisable(GLenum);
extern void glCullFace(GLenum);
extern void glDepthMask(GLboolean);
extern void glFrontFace(GLenum);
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
extern void glUniform3f(GLint, GLfloat, GLfloat, GLfloat);
extern void glUniformMatrix4fv(GLint, GLsizei, GLboolean, const GLfloat *);
extern void glUniformMatrix3fv(GLint, GLsizei, GLboolean, const GLfloat *);
extern void glEnableVertexAttribArray(GLuint);
extern void glVertexAttribPointer(GLuint, GLint, GLenum, GLubyte, GLsizei, const void *);
extern void glGenBuffers(GLsizei, GLuint *);
extern void glBindBuffer(GLenum, GLuint);
extern void glBufferData(GLenum, long, const void *, GLenum);
extern void glDrawArrays(GLenum, GLint, GLsizei);
extern void glFinish(void);
extern void glReadPixels(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void *);
extern GLenum glGetError(void);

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

#define GL_VENDOR 0x1F00
#define GL_RENDERER 0x1F01
#define GL_VERSION 0x1F02
#define GL_COLOR_BUFFER_BIT 0x4000
#define GL_DEPTH_BUFFER_BIT 0x0100
#define GL_TRIANGLES 0x0004
#define GL_FLOAT 0x1406
#define GL_COMPILE_STATUS 0x8B81
#define GL_LINK_STATUS 0x8B82
#define GL_ARRAY_BUFFER 0x8892
#define GL_STATIC_DRAW 0x88E4
#define GL_DEPTH_TEST 0x0B71
#define GL_CULL_FACE 0x0B44
#define GL_BACK 0x0405
#define GL_FRONT 0x0404
#define GL_CCW 0x0901
#define GL_RGBA 0x1908
#define GL_UNSIGNED_BYTE 0x1401
#define GL_FALSE 0
#define GL_POINTS 0x0000
#define GL_LINES 0x0001

#define W 320
#define H 170

/* ---------------------------------------------------------------- matrices */
typedef float M4[16];

static void m4_id(M4 m) { memset(m, 0, 64); m[0] = m[5] = m[10] = m[15] = 1; }

static void m4_mul(M4 o, const M4 a, const M4 b) {
    M4 r;
    for (int c = 0; c < 4; c++)
        for (int rw = 0; rw < 4; rw++)
            r[c * 4 + rw] = a[0 * 4 + rw] * b[c * 4 + 0] + a[1 * 4 + rw] * b[c * 4 + 1] +
                            a[2 * 4 + rw] * b[c * 4 + 2] + a[3 * 4 + rw] * b[c * 4 + 3];
    memcpy(o, r, 64);
}

static void m4_persp(M4 m, float fovy, float aspect, float zn, float zf) {
    float f = 1.0f / tanf(fovy * 0.5f);
    memset(m, 0, 64);
    m[0] = f / aspect; m[5] = f;
    m[10] = (zf + zn) / (zn - zf); m[11] = -1;
    m[14] = 2 * zf * zn / (zn - zf);
}

static void m4_look(M4 m, float ex, float ey, float ez, float cx, float cy, float cz,
                    float ux, float uy, float uz) {
    float fx = cx - ex, fy = cy - ey, fz = cz - ez;
    float l = sqrtf(fx * fx + fy * fy + fz * fz); fx /= l; fy /= l; fz /= l;
    float sx = fy * uz - fz * uy, sy = fz * ux - fx * uz, sz = fx * uy - fy * ux;
    l = sqrtf(sx * sx + sy * sy + sz * sz); sx /= l; sy /= l; sz /= l;
    float vx = sy * fz - sz * fy, vy = sz * fx - sx * fz, vz = sx * fy - sy * fx;
    memset(m, 0, 64);
    m[0] = sx; m[4] = sy; m[8] = sz;   m[12] = -(sx * ex + sy * ey + sz * ez);
    m[1] = vx; m[5] = vy; m[9] = vz;   m[13] = -(vx * ex + vy * ey + vz * ez);
    m[2] = -fx; m[6] = -fy; m[10] = -fz; m[14] = (fx * ex + fy * ey + fz * ez);
    m[15] = 1;
}

/* model = T(p) * Ry(ang) * S(s) */
static void m4_model(M4 m, float px, float py, float pz, float sxx, float syy, float szz,
                     float ang) {
    float c = cosf(ang), s = sinf(ang);
    M4 r, sc, tr, tmp;
    m4_id(r);  r[0] = c; r[2] = -s; r[8] = s; r[10] = c;
    m4_id(sc); sc[0] = sxx; sc[5] = syy; sc[10] = szz;
    m4_id(tr); tr[12] = px; tr[13] = py; tr[14] = pz;
    m4_mul(tmp, r, sc);
    m4_mul(m, tr, tmp);
}

static void m3_from_m4(M4 m, float *n) {
    /* inverse-transpose of upper 3x3 (affine, no shear) */
    float a = m[0], b = m[4], c = m[8];
    float d = m[1], e = m[5], f = m[9];
    float g = m[2], h = m[6], i = m[10];
    float det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if (fabsf(det) < 1e-9f) det = 1e-9f;
    float id = 1.0f / det;
    /* cofactor matrix / det == inverse-transpose */
    n[0] = (e * i - f * h) * id; n[3] = -(b * i - c * h) * id; n[6] = (b * f - c * e) * id;
    n[1] = -(d * i - f * g) * id; n[4] = (a * i - c * g) * id; n[7] = -(a * f - c * d) * id;
    n[2] = (d * h - e * g) * id; n[5] = -(a * h - b * g) * id; n[8] = (a * e - b * d) * id;
}

/* ------------------------------------------------------------------ meshes */
typedef struct { GLuint vbo; int count; } Mesh;

/* UV sphere with per-vertex normal == position (unit) */
static Mesh sphere(int seg, int ring) {
    static GLfloat v[64 * 33 * 6];
    int n = 0;
    for (int j = 0; j <= ring; j++) {
        float t = (float)j / ring;
        float phi = t * 3.14159265f;
        for (int i2 = 0; i2 <= seg; i2++) {
            float th = (float)i2 / seg * 6.2831853f;
            float x = sinf(phi) * cosf(th), y = cosf(phi), z = sinf(phi) * sinf(th);
            v[n++] = x; v[n++] = y; v[n++] = z;
            v[n++] = x; v[n++] = y; v[n++] = z;
        }
    }
    /* index as triangles via duplicate verts */
    static GLfloat tris[64 * 33 * 6 * 6];
    int m = 0;
    for (int j = 0; j < ring; j++)
        for (int i2 = 0; i2 < seg; i2++) {
            int a = j * (seg + 1) + i2, b = a + 1, c = a + (seg + 1), d = c + 1;
            int q[6] = {a, c, b, b, c, d};
            for (int k = 0; k < 6; k++) {
                memcpy(tris + m, v + q[k] * 6, 6 * sizeof(GLfloat));
                m += 6;
            }
        }
    Mesh me;
    glGenBuffers(1, &me.vbo);
    glBindBuffer(GL_ARRAY_BUFFER, me.vbo);
    glBufferData(GL_ARRAY_BUFFER, (long)m * sizeof(GLfloat), tris, GL_STATIC_DRAW);
    me.count = m / 6;
    return me;
}

/* ----------------------------------------------------------------- shaders */
static GLuint compile(GLenum type, const char *src) {
    GLuint s = glCreateShader(type);
    glShaderSource(s, 1, &src, NULL);
    glCompileShader(s);
    GLint ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
    if (!ok) { char log[2048] = {0}; glGetShaderInfoLog(s, sizeof log, NULL, log);
               fprintf(stderr, "compile: %s\n", log); exit(2); }
    return s;
}

static double now(void) {
    struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec * 1e-9;
}

int main(int argc, char **argv) {
    const char *out = argc > 1 ? argv[1] : "cat3d.ppm";
    EGLDisplay (*getpd)(unsigned, void *, const EGLint *) =
        (EGLDisplay(*)(unsigned, void *, const EGLint *))eglGetProcAddress("eglGetPlatformDisplayEXT");
    EGLDisplay dpy = getpd ? getpd(EGL_PLATFORM_SURFACELESS_MESA, NULL, NULL) : eglGetDisplay(NULL);
    EGLint maj, min;
    if (!dpy || !eglInitialize(dpy, &maj, &min)) { fprintf(stderr, "egl init fail\n"); return 1; }
    EGLint cfgattr[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RED_SIZE, 8, EGL_BLUE_SIZE, 8,
                        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, 0x3038};
    EGLConfig cfg; EGLint n = 0;
    eglChooseConfig(dpy, cfgattr, &cfg, 1, &n);
    EGLint pb[] = {EGL_WIDTH, W, EGL_HEIGHT, H, 0x3038};
    EGLSurface surf = eglCreatePbufferSurface(dpy, cfg, pb);
    EGLint ctxattr[] = {EGL_CONTEXT_CLIENT_VERSION, 2, 0x3038};
    EGLContext ctx = eglCreateContext(dpy, cfg, NULL, ctxattr);
    if (!eglMakeCurrent(dpy, surf, surf, ctx)) { fprintf(stderr, "makeCurrent fail\n"); return 1; }
    printf("GPU: %s | %s\n", glGetString(GL_RENDERER), glGetString(GL_VERSION));

    const char *vs =
        "precision highp float;\n"
        "attribute vec3 aPos; attribute vec3 aNrm;\n"
        "uniform mat4 uVP, uModel; uniform mat3 uNrmMat; uniform float uOutline;\n"
        "varying vec3 vN; varying vec3 vP;\n"
        "void main(){\n"
        "  vec3 p = aPos + aNrm * uOutline * 0.02;\n"
        "  vec3 wp = (uModel * vec4(p,1.0)).xyz;\n"
        "  vP = wp; vN = normalize(uNrmMat * aNrm);\n"
        "  gl_Position = uVP * vec4(wp, 1.0);\n"
        "}\n";
    const char *fs =
        "precision highp float;\n"
        "varying vec3 vN; varying vec3 vP;\n"
        "uniform vec3 uColor; uniform float uOutline; uniform float uGlow;\n"
        "void main(){\n"
        "  if (uOutline > 0.5) { gl_FragColor = vec4(0.06,0.06,0.08,1.0); return; }\n"
        "  vec3 N = normalize(vN);\n"
        "  vec3 L = normalize(vec3(-0.45, 0.75, 0.9));\n"
        "  float d = dot(N, L);\n"
        "  float band = 0.62 + 0.38 * smoothstep(-0.15, 0.75, d);\n"
        "  vec3 V = normalize(vec3(0.0,0.0,1.0) - vP);\n"
        "  float rim = pow(1.0 - max(dot(N, V), 0.0), 2.2) * 0.5;\n"
        "  vec3 c = uColor * band + vec3(0.55,0.75,1.0) * rim * 0.5 + uColor * uGlow;\n"
        "  gl_FragColor = vec4(c, 1.0);\n"
        "}\n";
    GLuint p = glCreateProgram();
    glAttachShader(p, compile(0x8B31, vs));
    glAttachShader(p, compile(0x8B30, fs));
    glLinkProgram(p);
    GLint ok = 0; glGetProgramiv(p, GL_LINK_STATUS, &ok);
    if (!ok) { char log[2048] = {0}; glGetProgramInfoLog(p, sizeof log, NULL, log);
               fprintf(stderr, "link: %s\n", log); return 2; }
    glUseProgram(p);

    GLint aPos = glGetAttribLocation(p, "aPos"), aNrm = glGetAttribLocation(p, "aNrm");
    GLint uVP = glGetUniformLocation(p, "uVP"), uModel = glGetUniformLocation(p, "uModel");
    GLint uNrmMat = glGetUniformLocation(p, "uNrmMat"), uColor = glGetUniformLocation(p, "uColor");
    GLint uOutline = glGetUniformLocation(p, "uOutline"), uGlow = glGetUniformLocation(p, "uGlow");

    Mesh ball = sphere(24, 14);

    M4 proj, view, vp;
    m4_persp(proj, 0.60f, (float)W / H, 0.1f, 20.0f);
    m4_look(view, 0.0f, 0.50f, 4.45f, 0.0f, 0.50f, 0.0f, 0, 1, 0);
    m4_mul(vp, proj, view);

    /* part list: x,y,z, sx,sy,sz, r,g,b, glow */
    struct Part { float x, y, z, sx, sy, sz, r, g, b, glow; };
    struct Part parts[] = {
        /* body + haunches */
        {0.00f, 0.02f, 0.00f, 0.62f, 0.52f, 0.52f, 0.22f, 0.22f, 0.25f, 0.0f},
        {0.00f, -0.38f, 0.16f, 0.58f, 0.24f, 0.42f, 0.26f, 0.26f, 0.29f, 0.0f},
        /* head */
        {0.00f, 0.86f, 0.02f, 0.66f, 0.60f, 0.58f, 0.24f, 0.24f, 0.27f, 0.0f},
        /* ears */
        {-0.42f, 1.34f, 0.02f, 0.17f, 0.30f, 0.14f, 0.20f, 0.20f, 0.23f, 0.0f},
        {0.42f, 1.34f, 0.02f, 0.17f, 0.30f, 0.14f, 0.20f, 0.20f, 0.23f, 0.0f},
        /* inner ears */
        {-0.42f, 1.30f, 0.13f, 0.10f, 0.20f, 0.08f, 0.62f, 0.30f, 0.38f, 0.0f},
        {0.42f, 1.30f, 0.13f, 0.10f, 0.20f, 0.08f, 0.62f, 0.30f, 0.38f, 0.0f},
        /* eyes (glow) */
        {-0.24f, 0.92f, 0.52f, 0.13f, 0.15f, 0.08f, 1.00f, 0.85f, 0.25f, 0.55f},
        {0.24f, 0.92f, 0.52f, 0.13f, 0.15f, 0.08f, 1.00f, 0.85f, 0.25f, 0.55f},
        /* pupils */
        {-0.24f, 0.92f, 0.58f, 0.045f, 0.115f, 0.03f, 0.05f, 0.05f, 0.06f, 0.0f},
        {0.24f, 0.92f, 0.58f, 0.045f, 0.115f, 0.03f, 0.05f, 0.05f, 0.06f, 0.0f},
        /* nose + muzzle highlight */
        {0.00f, 0.72f, 0.56f, 0.07f, 0.05f, 0.04f, 0.85f, 0.42f, 0.48f, 0.15f},
        /* chest patch */
        {0.00f, 0.40f, 0.44f, 0.26f, 0.30f, 0.14f, 0.86f, 0.86f, 0.90f, 0.10f},
        /* front paws */
        {-0.30f, 0.05f, 0.44f, 0.16f, 0.14f, 0.20f, 0.30f, 0.30f, 0.34f, 0.0f},
        {0.30f, 0.05f, 0.44f, 0.16f, 0.14f, 0.20f, 0.30f, 0.30f, 0.34f, 0.0f},
        /* tail: chain of spheres curving right */
        {0.58f, -0.10f, -0.18f, 0.11f, 0.11f, 0.11f, 0.24f, 0.24f, 0.27f, 0.0f},
        {0.80f, 0.10f, -0.22f, 0.10f, 0.10f, 0.10f, 0.24f, 0.24f, 0.27f, 0.0f},
        {0.92f, 0.34f, -0.20f, 0.09f, 0.09f, 0.09f, 0.28f, 0.28f, 0.31f, 0.0f},
    };
    const int NP = sizeof parts / sizeof parts[0];

    glViewport(0, 0, W, H);
    glEnable(GL_DEPTH_TEST);
    glClearColor(0.09f, 0.10f, 0.14f, 1.0f);

    /* frame draw */
    #define DRAW_FRAME(t) do {                                                   \
        glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);                      \
        glUniformMatrix4fv(uVP, 1, GL_FALSE, vp);                                \
        for (int pass = 1; pass < 2; pass++) {                                    \
            glUniform1f(uOutline, pass ? 0.0f : 1.0f);                            \
            if (pass == 0) { glEnable(GL_CULL_FACE); glCullFace(GL_FRONT); glDepthMask(0); } \
            else { glDisable(GL_CULL_FACE); glDepthMask(1); }                     \
            for (int i = 0; i < NP; i++) {                                        \
                M4 model, nrm; float nb[9];                                       \
                m4_model(model, parts[i].x, parts[i].y, parts[i].z,               \
                         parts[i].sx, parts[i].sy, parts[i].sz, 0.0f);            \
                m3_from_m4(model, nb);                                            \
                glUniformMatrix4fv(uModel, 1, GL_FALSE, model);                   \
                glUniformMatrix3fv(uNrmMat, 1, GL_FALSE, nb);                     \
                glUniform3f(uColor, parts[i].r, parts[i].g, parts[i].b);          \
                glUniform1f(uGlow, parts[i].glow);                                \
                glBindBuffer(GL_ARRAY_BUFFER, ball.vbo);                          \
                glEnableVertexAttribArray(aPos);                                  \
                glVertexAttribPointer(aPos, 3, GL_FLOAT, 0, 24, (void *)0);       \
                glEnableVertexAttribArray(aNrm);                                  \
                glVertexAttribPointer(aNrm, 3, GL_FLOAT, 0, 24, (void *)12);      \
                glDrawArrays(GL_TRIANGLES, 0, ball.count);                        \
            }                                                                     \
        }                                                                         \
    } while (0)

    DRAW_FRAME(0);
    glFinish();
    printf("gl error: 0x%x   tris/frame: %d\n", glGetError(), NP * ball.count);

    int N = 200;
    glFinish();
    double t0 = now();
    for (int i = 0; i < N; i++) DRAW_FRAME(i);
    glFinish();
    double t1 = now();
    printf("3D scene @320x170: %6.1f fps  (%.2f ms/frame, %d tris)\n",
           N / (t1 - t0), 1000 * (t1 - t0) / N, NP * ball.count);

    /* screenshot */
    unsigned char *px = malloc(W * H * 4);
    glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, px);
    FILE *f = fopen(out, "wb");
    fprintf(f, "P6\n%d %d\n255\n", W, H);
    for (int y = H - 1; y >= 0; y--)
        for (int x = 0; x < W; x++)
            fwrite(px + (y * W + x) * 4, 1, 3, f);
    fclose(f);
    printf("wrote %s\n", out);
    return 0;
}
