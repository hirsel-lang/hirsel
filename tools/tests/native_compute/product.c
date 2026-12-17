/* One translation unit per Compute product: each includes only its own generated header and
 * names its table through the header's `hirsel_compute()`. Compiled with -I<product output>
 * and -DPRODUCT_FN=<host-side name>. */
#include "hirsel_compute.h"

const HcApi *PRODUCT_FN(void);

const HcApi *PRODUCT_FN(void) {
    return hirsel_compute();
}
