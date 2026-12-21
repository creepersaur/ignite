#include <stdlib.h>
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT
#endif

struct Vec2 {
  int x;
  int y;
};
EXPORT struct Vec2 one() { return (struct Vec2){1, 2}; }
EXPORT int get_x(struct Vec2 v) { return v.x; }
EXPORT int add(int x, int y) { return x + y; }

EXPORT double *gold() {
  double *x = malloc(sizeof(double));
  *x = 67;
  return x;
}
EXPORT double money(double *ptr) { return *ptr; }
EXPORT void swap(double *a, double *b) {
	double temp = *a;
	*a = *b;
	*b = temp;
}
