// The rules of the app, which runs this code too.
const { defineConfig } = require('eslint/config');
const expo = require('eslint-config-expo/flat');

// There is no React here to read the version from, so it is named to keep the output quiet.
module.exports = defineConfig([expo, { settings: { react: { version: '19.3' } } }]);
