# Libraries

- **Where code comes from:** each project's own releases or git repository,
  checked against a sha256 or commit. cxpm hosts no code.
- **Mirrors:** a recipe can name other places with the same file. They're
  tried when the first doesn't answer, and checked against the same sha256.
- **Downloads** can be tar archives (any format your `tar` reads) or `.zip`.
  cxpm unpacks zips itself; it refuses files that would land outside the
  package folder, and symbolic links.
- CMake libraries are built static (`BUILD_SHARED_LIBS=OFF`, and
  `ZLIB_USE_STATIC_LIBS=ON` so CMake's zlib finder looks for the static file).
- **Cache:** sources and built libraries live in `~/.cxpm` (or `$CXPM_HOME`),
  shared by all projects. Each exact version is downloaded once, and built once per compiler,
  C++ standard and set of options. A registry library sees only the libraries
  it depends on while it builds, so adding another one doesn't rebuild it.
- **Two builds at once** (an editor and a terminal): the second waits until
  the first has built the library, then uses it.
- **How a library is built:**
  - it has a `cxpm.toml`: compiled inside your build with your flags;
  - it has a `CMakeLists.txt`: built once as a static library (optimized, with
    debug info) and installed into the cache. For registry libraries, cxpm then
    asks CMake how to use it: it configures a tiny project that links the
    recipe's targets and reads the include folders, defines and link line from
    what CMake generated (cached next to the library). Packages whose targets
    link another package's (`OpenGL::GL` in freeglut's) without loading it get
    that package loaded too, there and in `cxpm export cmake`. A CMake library
    that depends on a `sources` recipe (freeglut on GLU) gets its include
    folders on `CMAKE_INCLUDE_PATH`. Other libraries are used through their
    pkg-config file, or else the files they installed;
  - its recipe lists `sources` (libraries with no usable build system, like
    sqlite's amalgamation or imgui): compiled inside your build, like a cxpm
    library;
  - otherwise it's header-only (its `include/` folder, or its root).
- Before building, cxpm checks the system libraries a recipe lists for Linux
  (`pkg-config --exists`) and, if some are missing, prints the command that
  installs them for your package manager (apt, dnf or pacman). It's only a
  warning: some libraries (SDL) build without them and leave features out.
- A recipe's `subdir` points into the download, for libraries whose
  `CMakeLists.txt` lives in a subfolder (`build/cmake`).
