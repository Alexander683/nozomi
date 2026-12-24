#include <hwy/contrib/sort/vqsort.h>

extern "C" void vqsort_numbers(uint64_t* items, size_t len) { hwy::VQSort(items, len, hwy::SortAscending()); }
