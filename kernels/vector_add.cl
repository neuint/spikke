// Element-wise addition: c[i] = a[i] + b[i].
// One work-item per element; `n` guards against a padded global size.
__kernel void vector_add(__global const float* a,
                         __global const float* b,
                         __global float* c,
                         const uint n)
{
    const size_t i = get_global_id(0);
    if (i < n) {
        c[i] = a[i] + b[i];
    }
}
