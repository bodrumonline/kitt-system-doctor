/* glibc gave these functions new versions that only differ in how they report
 * errors through errno. Asking for the old ones lets a package built on a new
 * system run on older ones. Hidden, because the dynamic linker would otherwise
 * find these very functions when it looks for the old ones: an endless loop. */
#define OLD(result, name, args, call)                                    \
    __asm__(".symver old_" #name "," #name "@GLIBC_2.2.5");              \
    extern result old_##name args;                                       \
    __attribute__((visibility("hidden"))) result name args { return old_##name call; }

OLD(float, acosf, (float x), (x))
OLD(float, hypotf, (float x, float y), (x, y))
OLD(float, atan2f, (float y, float x), (y, x))
