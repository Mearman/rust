#include <errno.h>
#include <stddef.h>
#define __xpg_strerror_r __cosmo_gnu_xpg_strerror_r
#include <string.h>
#undef __xpg_strerror_r

/*
 * Cosmopolitan's libc declares `char *__xpg_strerror_r(int, char *, size_t)`
 * (the GNU contract), whereas Rust's `std::sys::io::error::unix::error_string`
 * links `__xpg_strerror_r` expecting the POSIX XSI signature returning `int`.
 *
 * Cosmopolitan's `strerror_r` implements the XSI `errno_t` contract (0 on
 * success, positive errno on failure). Redefining `__xpg_strerror_r` here and
 * linking this object before `-lcosmo` satisfies `std`'s reference without
 * pulling `__xpg_strerror_r.o` from `libcosmo.a`.
 */
int __xpg_strerror_r(int errnum, char *buf, size_t buflen) {
    return strerror_r(errnum, buf, buflen);
}
