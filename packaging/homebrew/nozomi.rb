class Nozomi < Formula
  desc "Programming language that aims to run like Rust and read like OCaml and Ruby"
  homepage "https://github.com/nozomi-lang/nozomi"
  version "0.1.0"
  license "Apache-2.0 WITH LLVM-exception"

  on_macos do
    on_arm do
      url "https://github.com/nozomi-lang/nozomi/releases/download/v#{version}/nozomi-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FOR_AARCH64_APPLE_DARWIN"
    end

    on_intel do
      url "https://github.com/nozomi-lang/nozomi/releases/download/v#{version}/nozomi-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FOR_X86_64_APPLE_DARWIN"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/nozomi-lang/nozomi/releases/download/v#{version}/nozomi-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FOR_AARCH64_UNKNOWN_LINUX_GNU"
    end

    on_intel do
      url "https://github.com/nozomi-lang/nozomi/releases/download/v#{version}/nozomi-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FOR_X86_64_UNKNOWN_LINUX_GNU"
    end
  end

  def install
    bin.install "nozomi"
  end

  def caveats
    <<~EOS
      `nozomi build` (and `nozomi run` for async, `par for`, and Rust crates)
      needs `rustc` 1.99-1.102 (https://rustup.rs), for example:
        rustup toolchain install 1.100.1 --component rust-src
        rustup default 1.100.1
    EOS
  end

  test do
    assert_match "nozomi run", shell_output("#{bin}/nozomi --help")
    (testpath/"hello.nz").write("let main () = print \"hello\"\n")
    assert_equal "hello\n", shell_output("#{bin}/nozomi run #{testpath}/hello.nz")
  end
end
