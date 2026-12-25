// Runs at the start of every JavaScript, also when Android starts it without a screen.
import { AppRegistry } from 'react-native';

import { readInBackground, startPhone } from './phone.ts';

/** The name is also in ReadingWorker.kt. */
AppRegistry.registerHeadlessTask('PocketopReading', () => readInBackground);
startPhone();
