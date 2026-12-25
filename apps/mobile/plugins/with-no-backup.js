// `allowBackup: false` does not count for a move to a new phone since Android 12. The rules are in
// modules/pocketop-phone, and take the place of those of expo-secure-store, which only leave out its
// own data.
const { AndroidConfig, withAndroidManifest } = require('expo/config-plugins');

module.exports = (config) =>
  withAndroidManifest(config, (config) => {
    const { $: app } = AndroidConfig.Manifest.getMainApplicationOrThrow(config.modResults);
    app['android:dataExtractionRules'] = '@xml/pocketop_no_backup';
    return config;
  });
