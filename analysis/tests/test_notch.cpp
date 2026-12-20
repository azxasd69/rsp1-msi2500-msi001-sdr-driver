#include "core/dsp/NotchBank.h"

#include <cmath>
#include <complex>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <vector>

using namespace sdrplay::dsp;

namespace {
constexpr double kPi = 3.14159265358979323846;

double toneAmp(const std::vector<std::int16_t> &xi, const std::vector<std::int16_t> &xq,
               double freqHz, double fsHz, std::size_t skip)
{
    std::complex<double> acc(0.0, 0.0);
    const std::size_t n = xi.size();
    for (std::size_t k = skip; k < n; ++k) {
        const double ph = 2.0 * kPi * freqHz * static_cast<double>(k) / fsHz;
        const std::complex<double> x(xi[k], xq[k]);
        acc += x * std::complex<double>(std::cos(ph), -std::sin(ph));
    }
    return std::abs(acc) / static_cast<double>(n - skip);
}

void fillTone(std::vector<std::int16_t> &xi, std::vector<std::int16_t> &xq,
              double freqHz, double fsHz, double amp, std::size_t n)
{
    xi.resize(n);
    xq.resize(n);
    for (std::size_t k = 0; k < n; ++k) {
        const double ph = 2.0 * kPi * freqHz * static_cast<double>(k) / fsHz;
        xi[k] = static_cast<std::int16_t>(std::llround(amp * std::cos(ph)));
        xq[k] = static_cast<std::int16_t>(std::llround(amp * std::sin(ph)));
    }
}

bool testDisabledBitExact()
{
    NotchConfig cfg;
    cfg.enabled = false;
    setNotchConfig(cfg);
    NotchBank bank;
    bank.configure(1536000.0, 288150000.0, true);
    std::vector<std::int16_t> xi{1, -2, 300, -4000}, xq{-7, 8, -9, 10000};
    const auto xi0 = xi;
    const auto xq0 = xq;
    bank.process(xi.data(), xq.data(), static_cast<std::uint32_t>(xi.size()));
    return !bank.enabled() && xi == xi0 && xq == xq0;
}

bool testBasebandNotch()
{
    const double fs = 1536000.0;
    const std::size_t n = 131072;
    NotchConfig cfg;
    cfg.enabled = true;
    cfg.bandwidthHz = 100.0;
    cfg.offsetsHz = {100000.0};
    setNotchConfig(cfg);
    NotchBank bank;
    bank.configure(fs, 0.0, true);
    std::vector<std::int16_t> xi, xq;
    fillTone(xi, xq, 100000.0, fs, 10000.0, n);
    const double before = toneAmp(xi, xq, 100000.0, fs, 32768);
    bank.process(xi.data(), xq.data(), static_cast<std::uint32_t>(n));
    const double after = toneAmp(xi, xq, 100000.0, fs, 32768);
    const double supp = 20.0 * std::log10(std::max(before, 1e-12) / std::max(after, 1e-12));
    std::printf("baseband notch suppression: %.2f dB\n", supp);
    if (supp < 35.0) return false;

    bank.configure(fs, 0.0, true);
    std::vector<std::int16_t> xi2, xq2;
    fillTone(xi2, xq2, 300000.0, fs, 10000.0, n);
    const double b2 = toneAmp(xi2, xq2, 300000.0, fs, 32768);
    bank.process(xi2.data(), xq2.data(), static_cast<std::uint32_t>(n));
    const double a2 = toneAmp(xi2, xq2, 300000.0, fs, 32768);
    const double loss = 20.0 * std::log10(std::max(a2, 1e-12) / std::max(b2, 1e-12));
    std::printf("passband tone change at +300 kHz: %.4f dB\n", loss);
    return std::abs(loss) < 0.05;
}

bool testRfAbsolute()
{
    const double fs = 1536000.0;
    const std::size_t n = 131072;
    NotchConfig cfg;
    cfg.enabled = true;
    cfg.bandwidthHz = 100.0;
    cfg.rfHz = {288000000.0};
    setNotchConfig(cfg);
    NotchBank bank;
    bank.configure(fs, 288150000.0, true);
    if (!bank.enabled() || bank.lineCount() != 1) return false;
    std::vector<std::int16_t> xi, xq;
    fillTone(xi, xq, 150000.0, fs, 10000.0, n);
    const double before = toneAmp(xi, xq, 150000.0, fs, 32768);
    bank.process(xi.data(), xq.data(), static_cast<std::uint32_t>(n));
    const double after = toneAmp(xi, xq, 150000.0, fs, 32768);
    const double supp = 20.0 * std::log10(std::max(before, 1e-12) / std::max(after, 1e-12));
    std::printf("rf_hz absolute notch suppression at -150 kHz: %.2f dB\n", supp);
    if (supp < 35.0) return false;

    bank.configure(fs, 288300000.0, true);
    std::vector<std::int16_t> xi2, xq2;
    fillTone(xi2, xq2, 300000.0, fs, 10000.0, n);
    const double b2 = toneAmp(xi2, xq2, 300000.0, fs, 32768);
    bank.process(xi2.data(), xq2.data(), static_cast<std::uint32_t>(n));
    const double a2 = toneAmp(xi2, xq2, 300000.0, fs, 32768);
    const double supp2 = 20.0 * std::log10(std::max(b2, 1e-12) / std::max(a2, 1e-12));
    std::printf("rf_hz moved notch suppression at -300 kHz: %.2f dB\n", supp2);
    return supp2 >= 35.0;
}

bool testHighFrequencyBandwidth()
{
    const double fs = 1536000.0;
    const std::size_t n = 131072;
    NotchConfig cfg;
    cfg.enabled = true;
    cfg.bandwidthHz = 100.0;
    cfg.offsetsHz = {749997.321};
    setNotchConfig(cfg);
    NotchBank bank;
    bank.configure(fs, 0.0, true);
    std::vector<std::int16_t> xi, xq;
    fillTone(xi, xq, 749997.571, fs, 10000.0, n);
    const double before = toneAmp(xi, xq, 749997.571, fs, 32768);
    bank.process(xi.data(), xq.data(), static_cast<std::uint32_t>(n));
    const double after = toneAmp(xi, xq, 749997.571, fs, 32768);
    const double supp = 20.0 * std::log10(std::max(before, 1e-12) / std::max(after, 1e-12));
    std::printf("750 kHz detuned notch suppression: %.2f dB\n", supp);
    return supp >= 35.0;
}

bool testDefaultConfig()
{
    NotchConfig cfg = defaultNotchConfig();
    std::printf("default config: enabled=%d lines=%zu bw=%.1f\n",
                cfg.enabled ? 1 : 0, cfg.rfHz.size(), cfg.bandwidthHz);
    return cfg.enabled && cfg.rfHz.size() >= 200 && cfg.bandwidthHz == 100.0;
}

bool testConfigFile()
{
    const char *path = "notch_test_tmp.conf";
    {
        std::ofstream f(path);
        f << "# test\nenabled=1\nbandwidth_hz=100\noffset_hz=-150000\nrf_hz=288000000\n";
    }
    NotchConfig cfg;
    std::string err;
    const bool ok = loadNotchConfigFile(path, cfg, err);
    std::remove(path);
    std::printf("config load: %s enabled=%d bw=%.1f offsets=%zu rf=%zu\n",
                ok ? "ok" : err.c_str(), cfg.enabled ? 1 : 0, cfg.bandwidthHz,
                cfg.offsetsHz.size(), cfg.rfHz.size());
    return ok && cfg.enabled && cfg.bandwidthHz == 100.0 && cfg.offsetsHz.size() == 1 &&
           cfg.rfHz.size() == 1 && cfg.offsetsHz[0] == -150000.0 && cfg.rfHz[0] == 288000000.0;
}
} // namespace

int main()
{
    bool ok = true;
    ok = testDisabledBitExact() && ok;
    ok = testBasebandNotch() && ok;
    ok = testRfAbsolute() && ok;
    ok = testHighFrequencyBandwidth() && ok;
    ok = testDefaultConfig() && ok;
    ok = testConfigFile() && ok;
    NotchConfig off;
    setNotchConfig(off);
    std::printf(ok ? "OK: all NotchBank tests passed\n" : "FAIL: NotchBank tests\n");
    return ok ? 0 : 1;
}
