class Pocketop < Formula
  desc "System monitor with history, alerts and a terminal interface"
  homepage "https://github.com/pixelactstudio/pocketop"
  version "@VERSION@"
  license "GPL-3.0-only"

  download = "https://github.com/pixelactstudio/pocketop/releases/download/v#{version}/pocketop"
  on_macos do
    on_arm do
      url "#{download}-aarch64-apple-darwin.tar.gz"
      sha256 "@SHA256:aarch64-apple-darwin.tar.gz@"
    end
    on_intel do
      url "#{download}-x86_64-apple-darwin.tar.gz"
      sha256 "@SHA256:x86_64-apple-darwin.tar.gz@"
    end
  end
  on_linux do
    on_arm do
      url "#{download}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "@SHA256:aarch64-unknown-linux-gnu.tar.gz@"
    end
    on_intel do
      url "#{download}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "@SHA256:x86_64-unknown-linux-gnu.tar.gz@"
    end
  end

  def install
    bin.install "pocketop"
    bin.install_symlink "pocketop" => "pkt"
    bash_completion.install "completions/pocketop.bash" => "pocketop"
    zsh_completion.install "completions/pocketop.zsh" => "_pocketop"
    fish_completion.install "completions/pocketop.fish"
  end

  def caveats
    <<~EOS
      The interface works right away. History and alerts need the agent:
        sudo #{opt_bin}/pocketop install
      Run it again after an upgrade, and before removing the formula:
        sudo #{opt_bin}/pocketop uninstall
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/pocketop --version")
  end
end
