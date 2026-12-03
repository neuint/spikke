// Parallel sum reduction, stage 1.
// Each work-group sums its slice into local memory with a tree reduction and
// writes a single partial sum. The host adds the (few) partial sums.
__kernel void reduce_sum(__global const float* input,
                         __global float* partial_sums,
                         __local float* scratch,
                         const uint n)
{
    const size_t gid = get_global_id(0);
    const size_t lid = get_local_id(0);
    const size_t group_size = get_local_size(0);

    // Grid-stride loop: each work-item accumulates several elements first,
    // so the global size can be much smaller than n.
    float acc = 0.0f;
    for (size_t i = gid; i < n; i += get_global_size(0)) {
        acc += input[i];
    }
    scratch[lid] = acc;
    barrier(CLK_LOCAL_MEM_FENCE);

    // Tree reduction in local memory (group_size must be a power of two).
    for (size_t offset = group_size / 2; offset > 0; offset >>= 1) {
        if (lid < offset) {
            scratch[lid] += scratch[lid + offset];
        }
        barrier(CLK_LOCAL_MEM_FENCE);
    }

    if (lid == 0) {
        partial_sums[get_group_id(0)] = scratch[0];
    }
}
