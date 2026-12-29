#include "AZKNeuralBackend.h"
#include <algorithm>
#include <cassert>
#include <chrono>
#include <cmath>
#include <iostream>
#include <sstream>
#include <vector>
using namespace std;
using Clock = chrono::steady_clock;
long us(Clock::time_point t) {
  return chrono::duration_cast<chrono::microseconds>(Clock::now() - t).count();
}
int main() {
  auto start = Clock::now();
  auto a = azk_neural_backend_v1();
  assert(a && a->size == sizeof(*a));
  auto m = a->load_model("z.gguf", true);
  assert(m);
  auto c = a->create_context(m, 2, false, true);
  assert(c);
  int v = a->vocab_size(m), eos = a->eos(m);
  cerr << a->revision << " init_us " << us(start) << " vocab " << v << endl;
  auto enc = [&](string s, bool bos) {
    vector<int> t(256);
    int n = a->tokenize(m, s.data(), s.size(), t.data(), 256, bos);
    assert(n > 0 && n < 256);
    t.resize(n);
    return t;
  };
  auto reset = [&]() { assert(a->remove_sequence(c, 0, 0, -1)); };
  string line;
  while (getline(cin, line)) {
    istringstream in(line);
    string prompt, x;
    getline(in, prompt, '\t');
    auto t = Clock::now();
    reset();
    auto p = enc(prompt, true);
    int n = p.size();
    assert(!a->decode(c, p.data(), n, 0, 0, n - 1));
    string out;
    bool ended = false;
    for (int i = 0; i < 160; i++) {
      auto f = a->logits(c);
      int id = max_element(f, f + v) - f;
      if (id == eos) {
        ended = true;
        break;
      }
      char buf[256];
      int len = a->token_piece(m, id, buf, 256);
      assert(len >= 0 && len <= 256);
      out.append(buf, len);
      assert(!a->decode(c, &id, 1, n + i, 0, 0));
    }
    cout << us(t) << "\t";
    if (!ended)
      cout << "!";
    for (unsigned char b : out)
      printf("%02x", b);
    t = Clock::now();
    reset();
    p = enc(prompt, true);
    int pos = 0;
    while (getline(in, x, '\t')) {
      auto y = enc(x, false);
      auto z = p;
      z.insert(z.end(), y.begin(), y.end());
      y.push_back(eos);
      assert(a->remove_sequence(c, 0, n - 1, -1));

      assert(
          !a->decode(c, z.data() + pos, z.size() - pos, pos, 0, n - 1 - pos));
      pos = n - 1;
      auto f = a->logits(c);
      double ll = 0;
      for (int id : y) {
        double mx = *max_element(f, f + v), sum = 0;
        for (int j = 0; j < v; j++)
          sum += exp(f[j] - mx);
        ll += f[id] - mx - log(sum);
        f += v;
      }
      assert(isfinite(ll));
      cout << "\t" << ll;
    }
    cout << "\t" << us(t) << endl;
  }
  a->free_context(c);
  a->free_model(m);
}
