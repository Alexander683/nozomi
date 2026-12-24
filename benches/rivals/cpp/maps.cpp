// The Map benchmarks with ankerl::unordered_dense, which keeps its entries in a
// list, as Nozomi's Map does.
#include <ankerl/unordered_dense.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <string>
#include <string_view>
#include <vector>

using ankerl::unordered_dense::map;
using u32 = uint32_t;
using u64 = uint64_t;

struct Random {
    u64 state = 42;
    u64 next() { return state = state * 6364136223846793005u + 1442695040888963407u; }
};

// Finds a std::string by a part of a text, without making one.
struct TextHash {
    using is_transparent = void;
    using is_avalanching = void;
    u64 operator()(std::string_view x) const { return ankerl::unordered_dense::hash<std::string_view>{}(x); }
};
using TextMap = map<std::string, u32, TextHash, std::equal_to<>>;

extern "C" const char* rivals_words(size_t size, size_t* len);

extern "C" {
void map_insert() {
    Random random;
    size_t total = 0;
    for (int round = 0; round < 40; round++) {
        map<u64, u64> m;
        for (u64 i = 0; i < 100000; i++) m.insert_or_assign(random.next() >> 20, i);
        total += m.size();
    }
    printf("%zu\n", total);
}

void map_get() {
    Random random;
    std::vector<u64> keys;
    map<u64, u64> m;
    for (u64 i = 0; i < 100000; i++) {
        u64 key = random.next() >> 20;
        keys.push_back(key);
        m.insert_or_assign(key, i);
    }
    std::sort(keys.begin(), keys.end());
    u64 sum = 0;
    for (int round = 0; round < 60; round++)
        for (u64 key : keys)
            if (auto at = m.find(key); at != m.end()) sum += at->second;
    printf("%llu\n", sum);
}

void map_missing() {
    Random random;
    std::vector<u64> keys;
    map<u64, u64> m;
    for (u64 i = 0; i < 100000; i++) {
        u64 key = (random.next() >> 20) * 2;
        keys.push_back(key + 1);
        m.insert_or_assign(key, i);
    }
    std::sort(keys.begin(), keys.end());
    size_t found = 0;
    for (int round = 0; round < 60; round++)
        for (u64 key : keys) found += m.contains(key);
    printf("%zu\n", found);
}

void map_remove() {
    size_t steps = 1000000, size = 1000;
    Random random;
    std::vector<u64> keys;
    for (size_t i = 0; i < steps; i++) keys.push_back(random.next() >> 20);
    map<u64, size_t> m;
    size_t sum = 0;
    for (size_t i = 0; i < steps; i++) {
        m.insert_or_assign(keys[i], i);
        if (i >= size)
            if (auto gone = m.extract(keys[i - size])) sum += gone->second;
    }
    printf("%zu %zu\n", sum, m.size());
}

void map_loop() {
    Random random;
    map<u64, u64> m;
    for (u64 i = 0; i < 100000; i++) m.insert_or_assign(random.next() >> 20, i);
    u64 sum = 0;
    for (int round = 0; round < 1000; round++)
        for (auto& [key, value] : m) sum += key ^ value;
    printf("%llu\n", sum);
}

void map_small() {
    u64 sum = 0;
    for (u64 round = 0; round < 400000; round++) {
        map<u64, u64> m;
        for (u64 i = 0; i < 8; i++) m.insert_or_assign(round + i * 977, i);
        for (u64 i = 0; i < 8; i++)
            if (auto at = m.find(round + i * 977); at != m.end()) sum += at->second;
    }
    printf("%llu\n", sum);
}

void map_big() {
    u64 size = 3000000;
    map<u64, u64> m;
    Random random;
    for (u64 i = 0; i < size; i++) m.insert_or_assign(random.next() >> 20, i);
    u64 sum = 0;
    random = Random();
    for (u64 i = 0; i < size; i++) {
        u64 state = random.next();
        if (auto at = m.find(state >> 20); at != m.end()) sum += at->second;
        if (m.contains(state >> 19)) sum += 1;
    }
    printf("%llu %zu\n", sum, m.size());
}

void map_text() {
    std::vector<std::string> keys, others;
    for (u32 i = 0; i < 50000; i++) {
        u32 n = i * 2654435761u % 1000003;
        keys.push_back("user-" + std::to_string(n));
        others.push_back("guest-" + std::to_string(n));
    }
    TextMap m;
    for (u32 i = 0; i < 50000; i++) m.insert_or_assign(keys[i], i);
    size_t sum = 0;
    for (int round = 0; round < 40; round++) {
        for (auto& key : keys)
            if (auto at = m.find(key); at != m.end()) sum += at->second;
        for (auto& key : others) sum += m.contains(key);
    }
    printf("%zu %zu\n", sum, m.size());
}

void wordcount() {
    size_t len;
    const char* start = rivals_words(200000, &len);
    std::string_view text(start, len);
    size_t total = 0;
    TextMap counts;
    for (int round = 0; round < 10; round++) {
        counts = TextMap();
        for (size_t at = 0; at < text.size();) {
            size_t end = text.find(' ', at);
            if (end == text.npos) end = text.size();
            if (end > at) counts[text.substr(at, end - at)]++;
            at = end + 1;
        }
        total += counts.size();
    }
    printf("%zu %u\n", total, counts["river"]);
}
}
