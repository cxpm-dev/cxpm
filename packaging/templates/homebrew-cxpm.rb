# For a tap (cxpm-dev/homebrew-tap): brew install cxpm-dev/tap/cxpm
class Cxpm < Formula
  desc "All-in-one C++ toolchain: create, build, run, test and add libraries"
  homepage "https://cxpm.dev"
  version "@VERSION@"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/cxpm-dev/cxpm/releases/download/v@VERSION@/cxpm-aarch64-apple-darwin.tar.gz"
      sha256 "@SHA_MACOS_ARM@"
    end
    on_intel do
      url "https://github.com/cxpm-dev/cxpm/releases/download/v@VERSION@/cxpm-x86_64-apple-darwin.tar.gz"
      sha256 "@SHA_MACOS_INTEL@"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/cxpm-dev/cxpm/releases/download/v@VERSION@/cxpm-x86_64-unknown-linux-musl.tar.gz"
      sha256 "@SHA_LINUX@"
    end
  end

  depends_on "cmake"
  depends_on "ninja"
  depends_on "pkgconf"

  def install
    bin.install "cxpm"
  end

  test do
    assert_match "cxpm #{version}", shell_output("#{bin}/cxpm --version")
  end
end
