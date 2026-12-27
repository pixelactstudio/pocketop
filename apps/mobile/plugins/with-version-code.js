// Android wants a number that grows with every version: 0.2.1 is 2001. A nightly has the one of the
// release it leads to, so that the release installs over it.
module.exports = (config) => {
  const parts = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})(-nightly\.\d{8})?$/.exec(config.version);
  if (!parts) throw new Error(`Not a version: ${config.version}`);
  const [major, minor, patch] = parts.slice(1, 4).map(Number);
  config.android.versionCode = major * 1_000_000 + minor * 1_000 + patch;
  return config;
};
