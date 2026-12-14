# Test cxpm in 15 minutes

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
   Run `cxpm run` in its folder, with no setup
   ([Use your existing code](existing-code.md)). It finds your sources,
   `include/` and `libs/` folders, or uses your `CMakeLists.txt`.

4. **Tell us:** [open an issue](https://github.com/cxpm-dev/cxpm/issues/new/choose)
   with what you ran, what happened, and what `cxpm doctor` prints. "I expected
   X and got Y" is enough.
