const { getPostHogExpoConfig } = require('posthog-react-native/metro');

// Gives each bundle an ID, by which PostHog finds the source map for the stack of a crash.
module.exports = getPostHogExpoConfig(__dirname);
