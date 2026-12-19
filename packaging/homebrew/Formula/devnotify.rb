class Devnotify < Formula
  desc "Get notified when long-running commands finish"
  homepage "https://github.com/OumarouSandaSouley/Dev-Notify"
  url "https://github.com/OumarouSandaSouley/Dev-Notify/releases/download/v2.0.0/devnotify-cli-2.0.0-x86_64-unknown-linux-gnu.tar.gz"
  sha256 "863e0ce5897ea62dee5bcb1d607e3e6a8b6be7fa99ad91a6c5da00ca8915b24a"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/OumarouSandaSouley/Dev-Notify/releases/download/v2.0.0/devnotify-cli-2.0.0-aarch64-apple-darwin.tar.gz"
      sha256 "4a8ac39d77d18e03afc7079f9f91a018ee6ca62bd4ec7206d5c541c97dd4f675"
    end
    on_intel do
      url "https://github.com/OumarouSandaSouley/Dev-Notify/releases/download/v2.0.0/devnotify-cli-2.0.0-x86_64-apple-darwin.tar.gz"
      sha256 "1ba4d807a40ea65509a11fe3a1d4530c911f7eb9a82e64c26e904dcfa8cda725"
    end
  end

  on_linux do
    depends_on arch: :x86_64
    depends_on "alsa-lib"
  end

  def install
    bin.install "devnotify"
  end

  test do
    assert_match "devnotify #{version}", shell_output("#{bin}/devnotify --version")
  end
end

