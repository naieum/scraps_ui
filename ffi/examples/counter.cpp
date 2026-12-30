// A standalone C++17 host for the Rust renderer. No C++ BamboUI dependency.
#include <bamboo/embedded_rust.h>
#include <cstdint>
#include <fstream>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace {
constexpr std::uint32_t width = 360, height = 180;
constexpr char document[] = R"json({
  "schema":1,
  "title":"C++ counter",
  "state":{"count":0},
  "root":{
    "type":"col",
    "style":{"background":"#171a22","align-items":"center","justify-content":"center","gap":"16px"},
    "children":[
      {"type":"text","props":{"value":{"bind":"count","format":"Count  {}"},"size":28}},
      {"type":"button","key":"plus","props":{"value":"Add one"},
       "style":{"width":"164px","height":"44px","background":"#84e6bc","color":"#10271c"},
       "click":{"action":"increment","key":"count","by":1}}
    ]
  }
})json";

using Host = std::unique_ptr<BambooEmbedded, decltype(&bamboo_embedded_destroy)>;

void check(bool ok) {
    if (!ok) {
        const auto *err = bamboo_last_error();
        throw std::runtime_error(err && *err ? err : "BamboUI host call failed");
    }
}

std::string count(BambooEmbedded *host) {
    const auto *result = bamboo_embedded_get_state(host, "count");
    check(result != nullptr);
    return result;
}

void save_ppm(const char *path, const std::vector<std::uint8_t>& pixels) {
    std::ofstream file(path, std::ios::binary);
    file.exceptions(std::ios::failbit | std::ios::badbit);
    file << "P6\n" << width << " " << height << "\n255\n";
    for (std::size_t i = 0; i < pixels.size(); i += 4) {
        file.write(reinterpret_cast<const char*>(&pixels[i]), 3);
    }
}
} // namespace

int main(int argc, char **argv) try {
    Host host(bamboo_embedded_create_document(document), bamboo_embedded_destroy);
    check(host != nullptr);
    auto *ui = host.get();
    std::vector<std::uint8_t> pixels(width * height * 4);
    auto frame = [&](double time) {
        check(bamboo_embedded_render_at(ui, width, height, 1, time,
                                        pixels.data(), pixels.size()));
    };

    check(bamboo_embedded_set_state(ui, "count", "40"));
    frame(0);
    const auto before = pixels;
    bamboo_embedded_pointer(ui, width / 2.f, 115.f);
    bamboo_embedded_mouse(ui, 1);
    bamboo_embedded_mouse(ui, 0);
    frame(0.25);
    if (count(ui) != "41" || before == pixels) {
        throw std::runtime_error("pointer input failed to update the counter");
    }
    // Space activates the focused button just as it does in a Rust application.
    check(bamboo_embedded_key(ui, "Space", 1, 0, 0));
    check(bamboo_embedded_key(ui, "Space", 0, 0, 0));
    frame(0.5);
    if (count(ui) != "42") {
        throw std::runtime_error("keyboard input failed to update the counter");
    }
    if (argc > 1) save_ppm(argv[1], pixels);
    std::cout << "C++ host rendered count " << count(ui) << '\n';
    return 0;
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
