// Tiled matrix multiply: C[M x N] = A[M x K] * B[K x N], row-major.
// Each work-group loads TILE x TILE blocks of A and B into local memory so
// every global element is read once per tile instead of once per output.
#ifndef TILE
#define TILE 16
#endif

__kernel void matmul(__global const float* A,
                     __global const float* B,
                     __global float* C,
                     const uint M,
                     const uint N,
                     const uint K)
{
    const uint col = get_global_id(0);
    const uint row = get_global_id(1);
    const uint lc  = get_local_id(0);
    const uint lr  = get_local_id(1);

    __local float As[TILE][TILE];
    __local float Bs[TILE][TILE];

    float acc = 0.0f;
    const uint tiles = (K + TILE - 1) / TILE;
    for (uint t = 0; t < tiles; ++t) {
        const uint a_col = t * TILE + lc;
        const uint b_row = t * TILE + lr;
        As[lr][lc] = (row < M && a_col < K) ? A[row * K + a_col] : 0.0f;
        Bs[lr][lc] = (b_row < K && col < N) ? B[b_row * N + col] : 0.0f;
        barrier(CLK_LOCAL_MEM_FENCE);

        for (uint k = 0; k < TILE; ++k) {
            acc += As[lr][k] * Bs[k][lc];
        }
        barrier(CLK_LOCAL_MEM_FENCE);
    }

    if (row < M && col < N) {
        C[row * N + col] = acc;
    }
}
