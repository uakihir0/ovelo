int answer(void) { return 42; }
int addmul(int a, int b) { return a * 2 + b; }
static int hidden(void) { return 7; }
int caller(void) { return hidden(); }
