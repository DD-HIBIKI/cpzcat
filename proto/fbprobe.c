/* Probe: what does /dev/fb0 really look like, and do writes survive? */
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <linux/fb.h>

int main(void) {
    int fd = open("/dev/fb0", O_RDWR);
    if (fd < 0) { perror("open"); return 1; }
    struct fb_var_screeninfo v;
    struct fb_fix_screeninfo f;
    if (ioctl(fd, FBIOGET_VSCREENINFO, &v) < 0) { perror("vinfo"); return 1; }
    if (ioctl(fd, FBIOGET_FSCREENINFO, &f) < 0) { perror("finfo"); return 1; }
    printf("res %ux%u bpp %u xoff %u yoff %u line %u smem %u accel %u\n",
           v.xres, v.yres, v.bits_per_pixel, v.xoffset, v.yoffset,
           f.line_length, f.smem_len, f.accel);
    printf("rgba %u/%u %u/%u %u/%u\n", v.red.offset, v.red.length,
           v.green.offset, v.green.length, v.blue.offset, v.blue.length);

    uint8_t *mem = mmap(NULL, f.smem_len, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (mem == MAP_FAILED) { perror("mmap"); return 1; }

    size_t frame = (size_t)v.xres * v.yres * 2;
    uint8_t *tmp = malloc(frame);
    for (uint32_t y = 0; y < v.yres; y++)
        for (uint32_t x = 0; x < v.xres; x++) {
            uint16_t p = (uint16_t)(((x * 31 / v.xres) << 11) | ((y * 63 / v.yres) << 5) | (31 - x * 31 / v.xres));
            memcpy(tmp + (y * v.xres + x) * 2, &p, 2);
        }
    uint8_t *dst = mem + (size_t)v.yoffset * f.line_length + (size_t)v.xoffset * 2;
    for (uint32_t y = 0; y < v.yres; y++)
        memcpy(dst + (size_t)y * f.line_length, tmp + (size_t)y * v.xres * 2, (size_t)v.xres * 2);

    usleep(200000);
    int same_now = memcmp(dst, tmp, frame) == 0;
    usleep(1500000);
    int same_later = memcmp(dst, tmp, frame) == 0;
    // count differing bytes
    size_t diff = 0;
    for (size_t i = 0; i < frame; i++) if (dst[i] != tmp[i]) diff++;
    printf("write at offset %zu: intact now=%d later=%d diffbytes=%zu/%zu\n",
           (size_t)v.yoffset * f.line_length + (size_t)v.xoffset * 2, same_now, same_later, diff, frame);
    return 0;
}
