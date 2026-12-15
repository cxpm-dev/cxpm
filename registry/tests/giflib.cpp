// Writes a 2x2 GIF to memory, reads it back and checks the pixels.
#include <gif_lib.h>
#include <cstring>
#include <iostream>
#include <vector>

struct Buffer {
    std::vector<GifByteType> data;
    size_t read = 0;
};

static int write_mem(GifFileType* gif, const GifByteType* bytes, int n) {
    auto* b = static_cast<Buffer*>(gif->UserData);
    b->data.insert(b->data.end(), bytes, bytes + n);
    return n;
}

static int read_mem(GifFileType* gif, GifByteType* bytes, int n) {
    auto* b = static_cast<Buffer*>(gif->UserData);
    if (b->read + n > b->data.size()) n = int(b->data.size() - b->read);
    std::memcpy(bytes, b->data.data() + b->read, n);
    b->read += n;
    return n;
}

int main() {
    Buffer buf;
    int err = 0;
    GifFileType* out = EGifOpen(&buf, write_mem, &err);
    if (!out) return 1;
    GifColorType colors[2] = {{0, 0, 0}, {255, 255, 255}};
    ColorMapObject* map = GifMakeMapObject(2, colors);
    GifPixelType rows[2][2] = {{0, 1}, {1, 0}};
    if (EGifPutScreenDesc(out, 2, 2, 1, 0, map) != GIF_OK) return 1;
    if (EGifPutImageDesc(out, 0, 0, 2, 2, false, nullptr) != GIF_OK) return 1;
    for (auto& row : rows)
        if (EGifPutLine(out, row, 2) != GIF_OK) return 1;
    if (EGifCloseFile(out, &err) != GIF_OK) return 1;
    GifFreeMapObject(map);

    GifFileType* in = DGifOpen(&buf, read_mem, &err);
    if (!in || DGifSlurp(in) != GIF_OK) return 1;
    const GifByteType* px = in->SavedImages[0].RasterBits;
    bool same = in->SWidth == 2 && in->SHeight == 2 && px[0] == 0 && px[1] == 1 && px[2] == 1 && px[3] == 0;
    DGifCloseFile(in, &err);
    if (!same) return 1;
    std::cout << "giflib " << GIFLIB_MAJOR << '.' << GIFLIB_MINOR << '.' << GIFLIB_RELEASE
              << ": " << buf.data.size() << "-byte GIF round trip ok\n";
}
