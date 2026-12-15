int answer(void) { return 42; }
int addmul(int a, int b) { return a * 2 + b; }
static int hidden(void) { return 7; }
int caller(void) { return hidden(); }

int global_counter = 99;
int *counter_ptr = &global_counter;
int (*answer_fp)(void) = answer;

int read_global(void) { return global_counter; }
int read_through_ptr(void) { return *counter_ptr; }
int call_through_fp(void) { return answer_fp(); }
void bump_global(void) { global_counter += 1; }

/* DT_INIT_ARRAY coverage: constructors run at load time. */
int ctor_ran = 0;
__attribute__((constructor)) static void elftest_init(void) { ctor_ran = 77; }
int read_ctor_ran(void) { return ctor_ran; }
