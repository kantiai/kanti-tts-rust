/* The voice engine. Visual Studio does not know __attribute__, and the code does not need it there. */
#if defined(_MSC_VER) && !defined(__clang__)
#define __attribute__(x)
#endif
#define KT_WEIGHTS "kt_weights.h"
#include "kt.c"
