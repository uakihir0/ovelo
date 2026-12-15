/* Weak symbol resolution: strong definition in the same lib wins;
 * the weak one is a fallback. */
__attribute__((weak)) int configurable_value(void) { return 5; }
int read_configurable(void) { return configurable_value(); }
