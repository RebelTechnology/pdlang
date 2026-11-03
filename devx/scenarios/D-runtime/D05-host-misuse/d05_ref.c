#include <stdlib.h>
int main(void) {
  int *p = malloc(4 * sizeof(int));
  p[4] = 1;
  return p[4];
}
