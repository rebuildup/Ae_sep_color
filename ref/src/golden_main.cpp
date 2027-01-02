// Golden generator for the sep_color render core.
//
// Builds fixed inputs, runs the OLD kernel (extracted verbatim into
// build/snapshot_kernel.inc) and dumps raw input/expected buffers plus a
// deterministic manifest.json for the Rust core equivalence tests.
//
// Usage: golden_main golden <outdir> <old_kernel_src>
//   <outdir>            receives cases/<case>/{input,expected}.d<depth>.raw
//                       and manifest.json
//   <old_kernel_src>    ref/snapshot/sep_color.cpp (hashed into the manifest)
//
// Raw dump format: little-endian, full rows including row padding, one file
// per (case, depth): cases/<case>/input.d<depth>.raw and
// cases/<case>/expected.d<depth>.raw.
#include "ae_stub.h"

#include "../kernel_abi.h"
#include "snapshot_kernel_entry.h"

#include <cinttypes>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <sys/stat.h>
#include <vector>

// ---------------------------------------------------------------------------
// Deterministic PRNG (replicated in the Rust tests; see crates/render-core
// tests/golden.rs).
// ---------------------------------------------------------------------------
static uint32_t lcg_next(uint32_t &s)
{
    s = s * 1664525u + 1013904223u;
    return s;
}

// Fill a byte buffer with an LCG stream, 4 bytes per word, little-endian.
static void lcg_fill(uint8_t *buf, size_t len, uint32_t seed)
{
    uint32_t s = seed;
    size_t i = 0;
    while (i + 4 <= len) {
        const uint32_t w = lcg_next(s);
        buf[i + 0] = static_cast<uint8_t>(w & 0xFFu);
        buf[i + 1] = static_cast<uint8_t>((w >> 8) & 0xFFu);
        buf[i + 2] = static_cast<uint8_t>((w >> 16) & 0xFFu);
        buf[i + 3] = static_cast<uint8_t>((w >> 24) & 0xFFu);
        i += 4;
    }
    if (i < len) {
        const uint32_t w = lcg_next(s);
        for (size_t j = 0; i < len; ++i, ++j) {
            buf[i] = static_cast<uint8_t>((w >> (8 * j)) & 0xFFu);
        }
    }
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), self-contained.
// ---------------------------------------------------------------------------
namespace {

struct Sha256Ctx {
    uint32_t h[8];
    uint64_t total_len;
    uint8_t buf[64];
    size_t buf_len;
};

const uint32_t K256[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
};

static inline uint32_t rotr(uint32_t x, int n) { return (x >> n) | (x << (32 - n)); }

static void sha256_compress(uint32_t *h, const uint8_t *block)
{
    uint32_t w[64];
    for (int i = 0; i < 16; ++i) {
        w[i] = (static_cast<uint32_t>(block[4 * i]) << 24) | (static_cast<uint32_t>(block[4 * i + 1]) << 16) |
               (static_cast<uint32_t>(block[4 * i + 2]) << 8) | static_cast<uint32_t>(block[4 * i + 3]);
    }
    for (int i = 16; i < 64; ++i) {
        const uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
        const uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
    for (int i = 0; i < 64; ++i) {
        const uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
        const uint32_t ch = (e & f) ^ (~e & g);
        const uint32_t t1 = hh + S1 + ch + K256[i] + w[i];
        const uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
        const uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        const uint32_t t2 = S0 + maj;
        hh = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }
    h[0] += a;
    h[1] += b;
    h[2] += c;
    h[3] += d;
    h[4] += e;
    h[5] += f;
    h[6] += g;
    h[7] += hh;
}

static void sha256_init(Sha256Ctx *ctx)
{
    ctx->h[0] = 0x6a09e667;
    ctx->h[1] = 0xbb67ae85;
    ctx->h[2] = 0x3c6ef372;
    ctx->h[3] = 0xa54ff53a;
    ctx->h[4] = 0x510e527f;
    ctx->h[5] = 0x9b05688c;
    ctx->h[6] = 0x1f83d9ab;
    ctx->h[7] = 0x5be0cd19;
    ctx->total_len = 0;
    ctx->buf_len = 0;
}

static void sha256_update(Sha256Ctx *ctx, const uint8_t *data, size_t len)
{
    ctx->total_len += len;
    while (len > 0) {
        const size_t take = std::min(len, sizeof(ctx->buf) - ctx->buf_len);
        memcpy(ctx->buf + ctx->buf_len, data, take);
        ctx->buf_len += take;
        data += take;
        len -= take;
        if (ctx->buf_len == sizeof(ctx->buf)) {
            sha256_compress(ctx->h, ctx->buf);
            ctx->buf_len = 0;
        }
    }
}

static void sha256_final(Sha256Ctx *ctx, uint8_t out[32])
{
    const uint64_t bit_len = ctx->total_len * 8ULL;
    uint8_t pad = 0x80;
    sha256_update(ctx, &pad, 1);
    const uint8_t zero = 0;
    while (ctx->buf_len != 56) {
        sha256_update(ctx, &zero, 1);
    }
    uint8_t len_be[8];
    for (int i = 0; i < 8; ++i) {
        len_be[i] = static_cast<uint8_t>((bit_len >> (56 - 8 * i)) & 0xFFu);
    }
    memcpy(ctx->buf + 56, len_be, 8);
    sha256_compress(ctx->h, ctx->buf);
    for (int i = 0; i < 8; ++i) {
        out[4 * i + 0] = static_cast<uint8_t>((ctx->h[i] >> 24) & 0xFFu);
        out[4 * i + 1] = static_cast<uint8_t>((ctx->h[i] >> 16) & 0xFFu);
        out[4 * i + 2] = static_cast<uint8_t>((ctx->h[i] >> 8) & 0xFFu);
        out[4 * i + 3] = static_cast<uint8_t>(ctx->h[i] & 0xFFu);
    }
}

static std::string sha256_hex(const void *data, size_t len)
{
    Sha256Ctx ctx;
    sha256_init(&ctx);
    sha256_update(&ctx, static_cast<const uint8_t *>(data), len);
    uint8_t digest[32];
    sha256_final(&ctx, digest);
    char hex[65];
    for (int i = 0; i < 32; ++i) {
        snprintf(hex + 2 * i, 3, "%02x", digest[i]);
    }
    return std::string(hex);
}

static std::string sha256_file(const char *path)
{
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "cannot open %s\n", path);
        exit(1);
    }
    Sha256Ctx ctx;
    sha256_init(&ctx);
    uint8_t chunk[65536];
    size_t n;
    while ((n = fread(chunk, 1, sizeof(chunk), f)) > 0) {
        sha256_update(&ctx, chunk, n);
    }
    fclose(f);
    uint8_t digest[32];
    sha256_final(&ctx, digest);
    char hex[65];
    for (int i = 0; i < 32; ++i) {
        snprintf(hex + 2 * i, 3, "%02x", digest[i]);
    }
    return std::string(hex);
}

} // namespace

// ---------------------------------------------------------------------------
// Case table.
// ---------------------------------------------------------------------------
enum Pattern { PATTERN_LCG = 0, PATTERN_ALPHA_MOD = 1, PATTERN_UNIFORM = 2, PATTERN_EXTREMES = 3 };

struct CaseDef {
    const char *name;
    int mode; // 1 = Line, 2 = Circle
    double angle_deg;
    int anchor_x;
    int anchor_y;
    double radius;
    int color_r, color_g, color_b;
    long dsx_num, dsx_den, dsy_num, dsy_den;
    int width, height;
    int in_pad, out_pad; // row padding bytes beyond width * pixel_size
    int pattern;
    int depths; // bitmask: 1<<8 / 1<<16 / 1<<32 -> use 8, 16, 32 flags below
};

#define DEPTH_ALL (1 | 2 | 4)
#define DEPTH_32_ONLY (4)

static const CaseDef kCases[] = {
    // name                mode angle anchor      radius color      ds(num/den)        size      pads     pattern      depths
    {"line_edge_v", 1, 0.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"line_diag", 1, 37.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"line_edge_h", 1, 90.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_normal", 2, 0.0, 30, 25, 18.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_r0", 2, 0.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_tiny", 2, 0.0, 32, 24, 0.05, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_offscreen", 2, 0.0, 200, 25, 10.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_fullcover", 2, 0.0, 32, 24, 200.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_corner", 2, 0.0, 0, 0, 14.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"circle_huge_neganchor", 2, 0.0, -40, -30, 3000.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"semi_transparent", 2, 0.0, 30, 25, 18.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_ALPHA_MOD, DEPTH_ALL},
    {"padded_stride", 2, 0.0, 30, 25, 18.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 8, 16, PATTERN_LCG, DEPTH_ALL},
    {"downsample_half", 2, 0.0, 30, 25, 18.0, 255, 0, 0, 1, 2, 1, 2, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"blend_swap_probe", 1, 0.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_UNIFORM, DEPTH_ALL},
    {"float_extremes", 1, 37.0, 32, 24, 0.0, 255, 0, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_EXTREMES, DEPTH_32_ONLY},
    // Supplementary effect colors (green/blue): the RGB channels are
    // symmetric in the kernel, these pin the channel mapping and exercise the
    // 16bpp conversion for other channels.
    {"circle_normal_green", 2, 0.0, 30, 25, 18.0, 0, 255, 0, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
    {"line_diag_blue", 1, 37.0, 32, 24, 0.0, 0, 0, 255, 1, 1, 1, 1, 64, 48, 0, 0, PATTERN_LCG, DEPTH_ALL},
};

static const int kNumCases = static_cast<int>(sizeof(kCases) / sizeof(kCases[0]));

static size_t pixel_size(int depth)
{
    switch (depth) {
    case 8: return 4;
    case 16: return 8;
    case 32: return 16;
    default: return 0;
    }
}

static uint8_t *alloc_aligned(size_t len)
{
    void *p = nullptr;
    if (posix_memalign(&p, 64, len) != 0) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    return static_cast<uint8_t *>(p);
}

// Write the deterministic pixel content for a case into the input buffer.
static void gen_input(const CaseDef &c, int depth, int case_index, uint8_t *buf, size_t stride)
{
    const size_t px = pixel_size(depth);
    uint32_t s = 0x8BADF00Du + static_cast<uint32_t>(case_index) * 31u + static_cast<uint32_t>(depth) * 7u;
    const size_t npix = static_cast<size_t>(c.width) * static_cast<size_t>(c.height);
    for (size_t i = 0; i < npix; ++i) {
        const size_t x = i % static_cast<size_t>(c.width);
        const size_t y = i / static_cast<size_t>(c.width);
        uint8_t *p = buf + y * stride + x * px;
        if (depth == 8) {
            uint32_t w = lcg_next(s);
            uint8_t b = static_cast<uint8_t>(w & 0xFFu);
            uint8_t g = static_cast<uint8_t>((w >> 8) & 0xFFu);
            uint8_t r = static_cast<uint8_t>((w >> 16) & 0xFFu);
            uint8_t a = static_cast<uint8_t>((w >> 24) & 0xFFu);
            if (c.pattern == PATTERN_ALPHA_MOD) {
                switch (i % 4) {
                case 0: a = 0; break;
                case 1: a = 128; break;
                case 2: a = 255; break;
                default: break; // keep LCG alpha
                }
            } else if (c.pattern == PATTERN_UNIFORM) {
                b = 200; g = 64; r = 128; a = 255;
            }
            p[0] = b; p[1] = g; p[2] = r; p[3] = a;
        } else if (depth == 16) {
            uint32_t w1 = lcg_next(s);
            uint32_t w2 = lcg_next(s);
            uint16_t ch[4] = {
                static_cast<uint16_t>(w1 & 0x7FFFu),
                static_cast<uint16_t>((w1 >> 15) & 0x7FFFu),
                static_cast<uint16_t>(w2 & 0x7FFFu),
                static_cast<uint16_t>((w2 >> 15) & 0x7FFFu),
            };
            if (c.pattern == PATTERN_ALPHA_MOD) {
                switch (i % 4) {
                case 0: ch[3] = 0; break;
                case 1: ch[3] = 16384; break;
                case 2: ch[3] = 32767; break;
                default: break;
                }
            } else if (c.pattern == PATTERN_UNIFORM) {
                ch[0] = 24000; ch[1] = 8000; ch[2] = 16000; ch[3] = 32768;
            }
            memcpy(p, ch, sizeof(ch)); // little-endian dump
        } else {
            float ch[4];
            if (c.pattern == PATTERN_EXTREMES && (i % 7 == 0)) {
                ch[0] = -0.25f; ch[1] = -1.5f; ch[2] = 2.0f; ch[3] = 0.5f;
            } else if (c.pattern == PATTERN_EXTREMES && (i % 7 == 1)) {
                ch[0] = 1.75f; ch[1] = 0.0625f; ch[2] = 0.9f; ch[3] = 1.0f;
            } else {
                for (int k = 0; k < 4; ++k) {
                    const uint32_t w = lcg_next(s);
                    ch[k] = static_cast<float>(w & 0xFFFFFFu) / 16777215.0f;
                }
            }
            if (c.pattern == PATTERN_ALPHA_MOD) {
                switch (i % 4) {
                case 0: ch[3] = 0.0f; break;
                case 1: ch[3] = 0.5f; break;
                case 2: ch[3] = 1.0f; break;
                default: break;
                }
            } else if (c.pattern == PATTERN_UNIFORM) {
                ch[0] = 0.8f; ch[1] = 0.25f; ch[2] = 0.5f; ch[3] = 1.0f;
            }
            memcpy(p, ch, sizeof(ch));
        }
    }
}

static int count_nonfinite(int depth, const uint8_t *buf, size_t stride, int width, int height)
{
    if (depth != 32) {
        return 0;
    }
    int n = 0;
    for (int y = 0; y < height; ++y) {
        const float *row = reinterpret_cast<const float *>(buf + static_cast<size_t>(y) * stride);
        for (int x = 0; x < width * 4; ++x) {
            if (!std::isfinite(row[x])) {
                ++n;
            }
        }
    }
    return n;
}

static void write_file(const std::string &path, const uint8_t *data, size_t len)
{
    FILE *f = fopen(path.c_str(), "wb");
    if (!f) {
        fprintf(stderr, "cannot write %s\n", path.c_str());
        exit(1);
    }
    if (fwrite(data, 1, len, f) != len) {
        fprintf(stderr, "short write %s\n", path.c_str());
        exit(1);
    }
    fclose(f);
}

static std::string json_escape(const char *s)
{
    std::string out;
    for (const char *p = s; *p; ++p) {
        out += *p;
    }
    return out;
}

int main(int argc, char **argv)
{
    if (argc < 4) {
        fprintf(stderr, "usage: %s golden <outdir> <old_kernel_src>\n", argv[0]);
        return 2;
    }
    const std::string outdir = argv[2];
    const std::string cases_dir = outdir + "/cases";
    const std::string manifest_path = outdir + "/manifest.json";

    const std::string kernel_sha = sha256_file(argv[3]);

    // Total golden entries (for JSON separators).
    size_t kTotalEntries = 0;
    for (int ci = 0; ci < kNumCases; ++ci) {
        for (int b = 0; b < 3; ++b) {
            if (kCases[ci].depths & (1 << b)) {
                ++kTotalEntries;
            }
        }
    }

    std::string manifest;
    manifest += "[\n";
    size_t entry_index = 0;

    for (int ci = 0; ci < kNumCases; ++ci) {
        const CaseDef &c = kCases[ci];
        for (int depth_bit = 0; depth_bit < 3; ++depth_bit) {
            const int depth = (depth_bit == 0) ? 8 : (depth_bit == 1) ? 16 : 32;
            if (!(c.depths & (1 << depth_bit))) {
                continue;
            }
            const size_t px = pixel_size(depth);
            const size_t in_stride = static_cast<size_t>(c.width) * px + static_cast<size_t>(c.in_pad);
            const size_t out_stride = static_cast<size_t>(c.width) * px + static_cast<size_t>(c.out_pad);
            const size_t in_len = in_stride * static_cast<size_t>(c.height);
            const size_t out_len = out_stride * static_cast<size_t>(c.height);

            uint8_t *in_buf = alloc_aligned(in_len);
            uint8_t *out_a = alloc_aligned(out_len);
            uint8_t *out_b = alloc_aligned(out_len);

            // Deterministic input and output-initialization streams.
            const uint32_t in_fill_seed = 0x12345678u + static_cast<uint32_t>(ci) * 1000003u + static_cast<uint32_t>(depth);
            const uint32_t out_fill_seed = 0xDEADBEEFu ^ (static_cast<uint32_t>(ci) * 2654435761u + static_cast<uint32_t>(depth) * 97u);
            lcg_fill(in_buf, in_len, in_fill_seed);
            gen_input(c, depth, ci, in_buf, in_stride);
            lcg_fill(out_a, out_len, out_fill_seed);
            lcg_fill(out_b, out_len, out_fill_seed);

            RefRenderArgs args;
            memset(&args, 0, sizeof(args));
            args.anchor_x_fixed = static_cast<A_long>(static_cast<int64_t>(c.anchor_x) << 16);
            args.anchor_y_fixed = static_cast<A_long>(static_cast<int64_t>(c.anchor_y) << 16);
            args.mode = static_cast<A_short>(c.mode);
            args.angle_fixed = static_cast<A_long>(c.angle_deg * 65536.0);
            args.radius = c.radius;
            args.color = PF_Pixel{255u, static_cast<A_u_char>(c.color_r), static_cast<A_u_char>(c.color_g),
                                  static_cast<A_u_char>(c.color_b)};
            args.dsx_num = c.dsx_num;
            args.dsx_den = c.dsx_den;
            args.dsy_num = c.dsy_num;
            args.dsy_den = c.dsy_den;

            PF_EffectWorld in_world;
            in_world.width = c.width;
            in_world.height = c.height;
            in_world.rowbytes = static_cast<A_long>(in_stride);
            in_world.data = in_buf;
            in_world.world_flags = (depth == 32)   ? PF_WorldFlag_FLOAT
                                  : (depth == 16) ? PF_WorldFlag_DEEP
                                                  : 0;

            PF_EffectWorld out_a_world = in_world;
            out_a_world.rowbytes = static_cast<A_long>(out_stride);
            out_a_world.data = out_a;
            PF_EffectWorld out_b_world = out_a_world;
            out_b_world.data = out_b;

            const PF_Err err_a = sep_color_ref_render(&args, &in_world, &out_a_world);
            const PF_Err err_b = sep_color_ref_render(&args, &in_world, &out_b_world);
            if (err_a != PF_Err_NONE || err_b != PF_Err_NONE) {
                fprintf(stderr, "case %s d%d render error %d/%d\n", c.name, depth, err_a, err_b);
                return 1;
            }
            if (memcmp(out_a, out_b, out_len) != 0) {
                fprintf(stderr, "case %s d%d ref nondeterminism detected\n", c.name, depth);
                return 1;
            }

            const std::string case_dir = cases_dir + "/" + c.name;
            if (mkdir(case_dir.c_str(), 0755) != 0) {
                // EEXIST is fine: `make golden` regenerates into the same tree.
                struct stat st;
                if (stat(case_dir.c_str(), &st) != 0 || !S_ISDIR(st.st_mode)) {
                    fprintf(stderr, "cannot create %s\n", case_dir.c_str());
                    return 1;
                }
            }
            const std::string in_path =
                case_dir + "/input.d" + std::to_string(depth) + ".raw";
            const std::string exp_path =
                case_dir + "/expected.d" + std::to_string(depth) + ".raw";
            write_file(in_path, in_buf, in_len);
            write_file(exp_path, out_a, out_len);

            char line[512];
            manifest += "  {\n";
            snprintf(line, sizeof(line), "    \"case\": \"%s\",\n", json_escape(c.name).c_str());
            manifest += line;
            snprintf(line, sizeof(line), "    \"depth\": %d,\n", depth);
            manifest += line;
            snprintf(line, sizeof(line), "    \"width\": %d,\n", c.width);
            manifest += line;
            snprintf(line, sizeof(line), "    \"height\": %d,\n", c.height);
            manifest += line;
            snprintf(line, sizeof(line), "    \"in_stride\": %zu,\n", in_stride);
            manifest += line;
            snprintf(line, sizeof(line), "    \"out_stride\": %zu,\n", out_stride);
            manifest += line;
            snprintf(line, sizeof(line), "    \"origin\": [%d, %d],\n", c.anchor_x, c.anchor_y);
            manifest += line;
            snprintf(line, sizeof(line), "    \"out_fill_seed\": %u,\n", out_fill_seed);
            manifest += line;
            snprintf(line, sizeof(line), "    \"params\": {\"mode\": %d, \"angle_deg\": %.17g, \"anchor\": [%d, %d], "
                                          "\"radius\": %.17g, \"color\": [%d, %d, %d], "
                                          "\"dsx\": [%ld, %ld], \"dsy\": [%ld, %ld]},\n",
                     c.mode, c.angle_deg, c.anchor_x, c.anchor_y, c.radius, c.color_r, c.color_g, c.color_b,
                     c.dsx_num, c.dsx_den, c.dsy_num, c.dsy_den);
            manifest += line;
            snprintf(line, sizeof(line), "    \"input_file\": \"cases/%s/input.d%d.raw\",\n",
                     json_escape(c.name).c_str(), depth);
            manifest += line;
            snprintf(line, sizeof(line), "    \"expected_file\": \"cases/%s/expected.d%d.raw\",\n",
                     json_escape(c.name).c_str(), depth);
            manifest += line;
            snprintf(line, sizeof(line), "    \"sha256_input\": \"%s\",\n", sha256_hex(in_buf, in_len).c_str());
            manifest += line;
            snprintf(line, sizeof(line), "    \"sha256_expected\": \"%s\",\n", sha256_hex(out_a, out_len).c_str());
            manifest += line;
            // Ref self-check: two renders on this machine are byte-identical
            // (iteration variance = 0), which justifies the pre-defined
            // tolerance for the 32bpp comparison.
            manifest += "    \"max_abs_err\": 0.0,\n";
            manifest += "    \"diff_pixels\": 0,\n";
            snprintf(line, sizeof(line), "    \"nonfinite\": %d,\n",
                     count_nonfinite(depth, out_a, out_stride, c.width, c.height));
            manifest += line;
            snprintf(line, sizeof(line), "    \"generated_by\": \"%s\",\n", REF_GENERATED_BY);
            manifest += line;
            snprintf(line, sizeof(line), "    \"baseline_sha\": \"%s\",\n", REF_BASELINE_SHA);
            manifest += line;
            snprintf(line, sizeof(line), "    \"kernel_sha256\": \"%s\"\n", kernel_sha.c_str());
            manifest += line;
            manifest += "  }";
            manifest += (entry_index + 1 < kTotalEntries) ? ",\n" : "\n";
            ++entry_index;

            free(in_buf);
            free(out_a);
            free(out_b);
        }
    }
    manifest += "]\n";

    FILE *mf = fopen(manifest_path.c_str(), "wb");
    if (!mf) {
        fprintf(stderr, "cannot write %s\n", manifest_path.c_str());
        return 1;
    }
    fwrite(manifest.data(), 1, manifest.size(), mf);
    fclose(mf);

    fprintf(stdout, "wrote %zu golden entries to %s (kernel sha256 %s)\n", entry_index, manifest_path.c_str(),
             kernel_sha.c_str());
    return 0;
}
