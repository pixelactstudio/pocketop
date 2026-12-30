// Android wants a number that grows with every build, and installs nothing over a higher one. Its
// digits are the major version, two for the minor, two for the patch and five for the build. The build
// of a nightly is its run number, and that of a release 99999, so that it installs over the nightly
// builds that lead to it: 0.1.1-nightly.20261228.11 is 10100011, and 0.1.1 is 10199999.
module.exports = (config) => {
  const parts = /^(\d)\.(\d{1,2})\.(\d{1,2})(?:-nightly\.\d{8}\.(\d{1,5}))?$/.exec(config.version);
  if (!parts) throw new Error(`Not a version: ${config.version}`);
  const [major, minor, patch, build] = [parts[1], parts[2], parts[3], parts[4] ?? 99_999].map(Number);
  const code = major * 1_000_000_000 + minor * 10_000_000 + patch * 100_000 + build;
  // The highest that Google Play takes, and a nightly must stay below its release.
  if (code > 2_100_000_000 || (parts[4] && build >= 99_999)) throw new Error(`No versionCode for ${config.version}`);
  config.android.versionCode = code;
  return config;
};
