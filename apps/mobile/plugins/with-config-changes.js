// Changing the font size of the phone would start the activity again, and every page with it. React
// Native takes the new size over by itself. For another display size it has to start again, because
// react-native-svg would go on drawing in the old one.
const { AndroidConfig, withAndroidManifest } = require('expo/config-plugins');

module.exports = (config) =>
  withAndroidManifest(config, (config) => {
    const { $: activity } = AndroidConfig.Manifest.getMainActivityOrThrow(config.modResults);
    const changes = new Set([...activity['android:configChanges'].split('|'), 'fontScale']);
    activity['android:configChanges'] = [...changes].join('|');
    return config;
  });
