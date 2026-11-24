typedef unsigned long usize;

struct utsname {
    char sysname[65];
    char nodename[65];
    char release[65];
    char version[65];
    char machine[65];
    char domainname[65];
};

static long syscall3(long number, long arg0, long arg1, long arg2) {
    register long a0 __asm__("a0") = arg0;
    register long a1 __asm__("a1") = arg1;
    register long a2 __asm__("a2") = arg2;
    register long a7 __asm__("a7") = number;
    __asm__ volatile("ecall"
                     : "+r"(a0)
                     : "r"(a1), "r"(a2), "r"(a7)
                     : "memory");
    return a0;
}

static long write(const char *buffer, usize length) {
    return syscall3(64, 1, (long)buffer, (long)length);
}

static long read(char *buffer, usize length) {
    return syscall3(63, 0, (long)buffer, (long)length);
}

static usize string_length(const char *string) {
    usize length = 0;
    while (string[length] != '\0') {
        ++length;
    }
    return length;
}

static int string_equal(const char *left, const char *right) {
    while (*left != '\0' && *left == *right) {
        ++left;
        ++right;
    }
    return *left == *right;
}

static void print(const char *string) {
    write(string, string_length(string));
}

static void run_command(char *line) {
    if (string_equal(line, "help")) {
        print("Commands: help, uname, echo TEXT, exit\r\n");
    } else if (string_equal(line, "uname")) {
        struct utsname name;
        if (syscall3(160, (long)&name, 0, 0) == 0) {
            print(name.sysname);
            print(" ");
            print(name.release);
            print(" ");
            print(name.machine);
            print("\r\n");
        } else {
            print("uname failed\r\n");
        }
    } else if (line[0] == 'e' && line[1] == 'c' && line[2] == 'h' &&
               line[3] == 'o' && line[4] == ' ') {
        print(line + 5);
        print("\r\n");
    } else if (string_equal(line, "exit")) {
        print("PID 1 cannot exit\r\n");
    } else if (line[0] != '\0') {
        print("Unknown command; type help\r\n");
    }
}

void _start(void) __attribute__((noreturn));

void _start(void) {
    char line[128];
    usize length = 0;

    print("\r\nRV64 Linux userspace shell\r\n");
    for (;;) {
        print("rv64gc-vm# ");
        length = 0;
        for (;;) {
            char byte;
            long result = read(&byte, 1);
            if (result <= 0) {
                continue;
            }
            if (byte == '\n' || byte == '\r') {
                line[length] = '\0';
                break;
            }
            if (length + 1 < sizeof(line)) {
                line[length++] = byte;
            }
        }
        run_command(line);
    }
}
