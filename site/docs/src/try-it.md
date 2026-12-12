# Try the beta

Thanks for testing! It takes about 15 minutes. Whatever breaks or confuses
you is exactly what we want to hear.

1. **Install** cxpm and run `cxpm doctor`: see [Install](install.md).

2. **Make a project:**

   ```sh
   cxpm init hello
   cd hello
   cxpm add fmt
   cxpm run
   ```

3. **Try your own code**, ideally a program that uses external libraries.
   Either copy its `.cpp`/`.hpp` files into `src/` of a new project and
   `cxpm add` its libraries (`cxpm search` lists them), or, if it has a
   `CMakeLists.txt`, run `cxpm init` in its folder
   ([Existing CMake projects](cmake.md)). Then `cxpm run`.

4. **Tell us:** [open an issue](https://github.com/cxpm-dev/cxpm/issues/new/choose)
   with what you ran, what happened, and what `cxpm doctor` prints. "I expected
   X and got Y" is enough.
