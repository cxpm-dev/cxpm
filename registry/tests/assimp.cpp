// assimp: load a tiny OBJ model from memory.
#include <assimp/Importer.hpp>
#include <assimp/postprocess.h>
#include <assimp/scene.h>
#include <cstring>
#include <iostream>
int main() {
    const char* obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    Assimp::Importer importer;
    const aiScene* scene = importer.ReadFileFromMemory(obj, std::strlen(obj), aiProcess_Triangulate, "obj");
    if (!scene || scene->mNumMeshes != 1) return 1;
    std::cout << "assimp: " << scene->mMeshes[0]->mNumVertices << " vertices\n";
}
