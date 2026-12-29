// One bounded request per process. Keep the private, pinned ABI outside Nihime.
#include "AZKNeuralBackend.h"
#include <algorithm>
#include <cmath>
#include <iostream>
#include <stdexcept>
#include <vector>
using namespace std;
int main(int argc, char **) try {
  if (argc != 1)
    return 1;
  string prompt, line;
  if (!getline(cin, prompt))
    return 1;
  vector<string> candidates;
  while (getline(cin, line))
    candidates.push_back(line);
  auto api = azk_neural_backend_v1();
  if (!api || api->size != sizeof(*api))
    return 2;
  auto model = api->load_model("z.gguf", true);
  if (!model)
    return 3;
  auto ctx = api->create_context(model, 2, false, true);
  if (!ctx)
    return 4;
  auto encode = [&](const string &s, bool bos) {
    vector<int> tokens(256);
    int size = api->tokenize(model, s.data(), s.size(), tokens.data(),
                             tokens.size(), bos);
    if (size <= 0 || size >= 256)
      throw runtime_error("token limit");
    tokens.resize(size);
    return tokens;
  };
  auto p = encode(prompt, true);
  int n = p.size(), v = api->vocab_size(model), eos = api->eos(model);
  string result;
  if (candidates.empty()) {
    if (api->decode(ctx, p.data(), n, 0, 0, n - 1))
      return 5;
    for (int i = 0;; i++) {
      auto f = api->logits(ctx);
      int id = max_element(f, f + v) - f;
      if (id == eos)
        break;
      if (i == 96 || result.size() > 384)
        return 6;
      char buf[128];
      int len = api->token_piece(model, id, buf, sizeof(buf));
      if (len <= 0 || len > 128)
        return 7;
      result.append(buf, len);
      if (api->decode(ctx, &id, 1, n + i, 0, 0))
        return 8;
    }
  } else {
    double best = -INFINITY;
    int pos = 0;
    for (const auto &word : candidates) {
      auto y = encode(word, false);
      auto z = p;
      z.insert(z.end(), y.begin(), y.end());
      y.push_back(eos);
      if (!api->remove_sequence(ctx, 0, n - 1, -1) ||
          api->decode(ctx, z.data() + pos, z.size() - pos, pos, 0, n - 1 - pos))
        return 9;
      pos = n - 1;
      auto f = api->logits(ctx);
      double ll = 0;
      for (int id : y) {
        double mx = *max_element(f, f + v), sum = 0;
        for (int j = 0; j < v; j++)
          sum += exp(f[j] - mx);
        ll += f[id] - mx - log(sum);
        f += v;
      }
      if (isfinite(ll) && ll > best) {
        best = ll;
        result = word;
      }
    }
  }
  api->free_context(ctx);
  api->free_model(model);
  cout << result;
  return result.empty() ? 10 : 0;
} catch (const exception &e) {
  cerr << e.what() << endl;
  return 11;
}
