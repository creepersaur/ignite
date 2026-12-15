#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT
#endif

#include <string.h>
EXPORT int str_len(const char* s) { return (int)strlen(s); }
EXPORT const char* greet(void) { return "hello from C"; }
EXPORT int first_char(const char* s) { return s[0]; }
