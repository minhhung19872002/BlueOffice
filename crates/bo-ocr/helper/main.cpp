// blueocr: text recognition for BlueEditor in a program of its own.
//
// It reads grey pictures from its input and writes words to its output; it opens no file, has no
// window and uses no network. The models are inside the program.
//
//   blueocr <languages, for example vie+eng>
//   in:  "page <width> <height> <dpi>\n" and width * height bytes (0 is black), again and again
//   out: "ready", then for each page lines of words separated by tabs, then "end":
//        block <left> <top> <right> <bottom>
//        par
//        line <x1> <y1> <x2> <y2> <row height> <descenders> <ascenders>    (the baseline)
//        word <left> <top> <right> <bottom> <confidence 0..100> <text>
//        error <what>    (instead of the lines of a page)
#include <fcntl.h>
#include <io.h>
#define NOMINMAX
#include <windows.h>

#include <tesseract/baseapi.h>
#include <tesseract/resultiterator.h>

#include <cstdio>
#include <cstring>
#include <memory>
#include <new>
#include <string>
#include <vector>

namespace {

// Largest picture taken: 120 million dots, a sheet of A3 at 600 dpi and more.
constexpr long long kMost = 120'000'000;

// Tesseract asks for "<folder>/<language>.traineddata".
bool Model(const char *path, std::vector<char> *data) {
  std::string name(path);
  const auto slash = name.find_last_of("/\\");
  if (slash != std::string::npos) name.erase(0, slash + 1);
  const auto dot = name.find('.');
  if (dot == std::string::npos || name.substr(dot) != ".traineddata") return false;
  name.erase(dot);
  HRSRC found = FindResourceA(nullptr, name.c_str(), MAKEINTRESOURCEA(10));
  if (!found) return false;
  HGLOBAL loaded = LoadResource(nullptr, found);
  const char *bytes = loaded ? static_cast<const char *>(LockResource(loaded)) : nullptr;
  const DWORD size = SizeofResource(nullptr, found);
  if (!bytes || size == 0) return false;
  data->assign(bytes, bytes + size);
  return true;
}

// The text of a word without the characters the output uses itself.
std::string Clean(const char *text) {
  std::string s(text ? text : "");
  while (!s.empty() && (s.back() == '\n' || s.back() == ' ')) s.pop_back();
  for (char &c : s) {
    if (c == '\t' || c == '\n' || c == '\r') c = ' ';
  }
  return s;
}

void Write(tesseract::TessBaseAPI &api) {
  using namespace tesseract;
  const std::unique_ptr<ResultIterator> it(api.GetIterator());
  if (!it) return;
  do {
    int l, t, r, b;
    if (it->IsAtBeginningOf(RIL_BLOCK) && it->BoundingBox(RIL_BLOCK, &l, &t, &r, &b)) {
      std::printf("block\t%d\t%d\t%d\t%d\n", l, t, r, b);
    }
    if (it->Empty(RIL_WORD) || !PTIsTextType(it->BlockType())) continue;
    if (it->IsAtBeginningOf(RIL_PARA)) std::printf("par\n");
    if (it->IsAtBeginningOf(RIL_TEXTLINE)) {
      int x1 = 0, y1 = 0, x2 = 0, y2 = 0;
      float height = 0, down = 0, up = 0;
      it->Baseline(RIL_TEXTLINE, &x1, &y1, &x2, &y2);
      it->RowAttributes(&height, &down, &up);
      std::printf("line\t%d\t%d\t%d\t%d\t%.2f\t%.2f\t%.2f\n", x1, y1, x2, y2, height, down, up);
    }
    const std::unique_ptr<char[]> text(it->GetUTF8Text(RIL_WORD));
    const std::string word = Clean(text.get());
    if (!word.empty() && it->BoundingBox(RIL_WORD, &l, &t, &r, &b)) {
      std::printf("word\t%d\t%d\t%d\t%d\t%.1f\t%s\n", l, t, r, b, it->Confidence(RIL_WORD),
                  word.c_str());
    }
  } while (it->Next(RIL_WORD));
}

}  // namespace

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  // No message boxes when it fails; the app sees the program end.
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
  tesseract::TessBaseAPI api;
  const std::vector<std::string> names{"debug_file"}, values{"nul"};
  if (api.Init("models/", 0, argv[1], tesseract::OEM_LSTM_ONLY, nullptr, 0, &names, &values, false,
               Model) != 0) {
    std::printf("error\tlanguage\n");
    return 3;
  }
  api.SetPageSegMode(tesseract::PSM_AUTO);
  std::printf("ready\n");
  std::fflush(stdout);
  char head[80];
  std::vector<unsigned char> dots;
  while (std::fgets(head, sizeof head, stdin)) {
    long long w = 0, h = 0;
    int dpi = 0;
    if (std::sscanf(head, "page %lld %lld %d", &w, &h, &dpi) != 3 || w < 1 || h < 1 ||
        w > 32767 || h > 32767 || w * h > kMost) {
      return 4;
    }
    try {
      dots.resize(static_cast<size_t>(w * h));
      if (std::fread(dots.data(), 1, dots.size(), stdin) != dots.size()) return 5;
      api.SetImage(dots.data(), static_cast<int>(w), static_cast<int>(h), 1, static_cast<int>(w));
      api.SetSourceResolution(dpi);
      if (api.Recognize(nullptr) == 0) {
        Write(api);
      } else {
        std::printf("error\trecognize\n");
      }
      api.Clear();
    } catch (const std::bad_alloc &) {
      std::printf("error\tmemory\n");
      std::fflush(stdout);
      return 6;
    }
    std::printf("end\n");
    std::fflush(stdout);
  }
  return 0;
}
