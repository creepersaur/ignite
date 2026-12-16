#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT
#endif


struct Vec2 {
	int x;
	int y;
};
EXPORT int get_x(struct Vec2 v) { return v.x; }
