/*
 * GazaOS Native Linux /dev/uinput Virtual Human Mouse & Keyboard Driver
 * Works natively on Ubuntu 26.04 LTS / GNOME 50 Wayland across ALL apps (Blender, Firefox, Terminal, etc.).
 */

#include <errno.h>
#include <fcntl.h>
#include <linux/input-event-codes.h>
#include <linux/uinput.h>
#include <stdint.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

static void emit_ev(int fd, uint16_t type, uint16_t code, int32_t val) {
    struct input_event ie;
    memset(&ie, 0, sizeof(ie));
    ie.type = type;
    ie.code = code;
    ie.value = val;
    ssize_t _ignored = write(fd, &ie, sizeof(ie));
    (void)_ignored;
}

static void emit_sync(int fd) {
    emit_ev(fd, EV_SYN, SYN_REPORT, 0);
}

int gaza_uinput_open(void) {
    int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
    if (fd < 0) {
        return -1;
    }

    /* Enable keyboard & mouse buttons */
    ioctl(fd, UI_SET_EVBIT, EV_KEY);
    for (int k = 1; k < 248; k++) {
        ioctl(fd, UI_SET_KEYBIT, k);
    }
    ioctl(fd, UI_SET_KEYBIT, BTN_LEFT);
    ioctl(fd, UI_SET_KEYBIT, BTN_RIGHT);
    ioctl(fd, UI_SET_KEYBIT, BTN_MIDDLE);
    ioctl(fd, UI_SET_KEYBIT, BTN_SIDE);
    ioctl(fd, UI_SET_KEYBIT, BTN_EXTRA);

    /* Enable pixel-exact absolute pointer coordinates (0..32767) */
    ioctl(fd, UI_SET_EVBIT, EV_ABS);
    ioctl(fd, UI_SET_ABSBIT, ABS_X);
    ioctl(fd, UI_SET_ABSBIT, ABS_Y);

    /* Enable smooth scroll wheel */
    ioctl(fd, UI_SET_EVBIT, EV_REL);
    ioctl(fd, UI_SET_RELBIT, REL_WHEEL);
    ioctl(fd, UI_SET_RELBIT, REL_HWHEEL);

    /* Configure ABS_X and ABS_Y axis ranges */
    struct uinput_abs_setup abs_x;
    memset(&abs_x, 0, sizeof(abs_x));
    abs_x.code = ABS_X;
    abs_x.absinfo.minimum = 0;
    abs_x.absinfo.maximum = 32767;
    abs_x.absinfo.resolution = 100;
    ioctl(fd, UI_ABS_SETUP, &abs_x);

    struct uinput_abs_setup abs_y;
    memset(&abs_y, 0, sizeof(abs_y));
    abs_y.code = ABS_Y;
    abs_y.absinfo.minimum = 0;
    abs_y.absinfo.maximum = 32767;
    abs_y.absinfo.resolution = 100;
    ioctl(fd, UI_ABS_SETUP, &abs_y);

    /* Register virtual input device */
    struct uinput_setup usetup;
    memset(&usetup, 0, sizeof(usetup));
    usetup.id.bustype = BUS_USB;
    usetup.id.vendor = 0x1d6b;
    usetup.id.product = 0x0a2a;
    usetup.id.version = 1;
    strncpy(usetup.name, "GazaOS Virtual Human Input", UINPUT_MAX_NAME_SIZE - 1);

    if (ioctl(fd, UI_DEV_SETUP, &usetup) < 0 || ioctl(fd, UI_DEV_CREATE) < 0) {
        close(fd);
        return -1;
    }

    /* Let libinput / Mutter register the new virtual pointer & keyboard */
    usleep(250000);
    return fd;
}

void gaza_uinput_move_abs(int fd, int abs_x, int abs_y) {
    if (fd < 0) return;
    if (abs_x < 0) abs_x = 0;
    if (abs_x > 32767) abs_x = 32767;
    if (abs_y < 0) abs_y = 0;
    if (abs_y > 32767) abs_y = 32767;
    emit_ev(fd, EV_ABS, ABS_X, abs_x);
    emit_ev(fd, EV_ABS, ABS_Y, abs_y);
    emit_sync(fd);
}

void gaza_uinput_button(int fd, int btn_code, int down) {
    if (fd < 0) return;
    emit_ev(fd, EV_KEY, (uint16_t)btn_code, down ? 1 : 0);
    emit_sync(fd);
}

void gaza_uinput_scroll(int fd, int dy, int dx) {
    if (fd < 0) return;
    if (dy != 0) emit_ev(fd, EV_REL, REL_WHEEL, dy);
    if (dx != 0) emit_ev(fd, EV_REL, REL_HWHEEL, dx);
    emit_sync(fd);
}

void gaza_uinput_key(int fd, int key_code, int down) {
    if (fd < 0 || key_code <= 0) return;
    emit_ev(fd, EV_KEY, (uint16_t)key_code, down ? 1 : 0);
    emit_sync(fd);
}

void gaza_uinput_close(int fd) {
    if (fd >= 0) {
        ioctl(fd, UI_DEV_DESTROY);
        close(fd);
    }
}
