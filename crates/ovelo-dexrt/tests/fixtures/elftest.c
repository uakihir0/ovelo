int answer(void) { return 42; }
int addmul(int a, int b) { return a * 2 + b; }
static int hidden(void) { return 7; }
int caller(void) { return hidden(); }

/* Data relocation coverage: global data + function pointers force
 * R_AARCH64_RELATIVE relocs in the data segment. */
int global_counter = 99;
int *counter_ptr = &global_counter;
int (*answer_fp)(void) = answer;

int read_global(void) { return global_counter; }
int read_through_ptr(void) { return *counter_ptr; }
int call_through_fp(void) { return answer_fp(); }
void bump_global(void) { global_counter += 1; }
