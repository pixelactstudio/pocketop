import assert from 'node:assert/strict';
import { test } from 'node:test';

import { around, diskSensor, fanNames, graphicsLimit, mainSensor, nearLimit, processorHeat, sensorName, sensorNames } from './sensors.ts';

const at = (label: string, celsius: number) => ({ label, celsius, critical: null });

test('the processor is as hot as its hottest sensor', () => {
  assert.equal(processorHeat([at('coretemp Package id 0', 50), at('coretemp Core 3', 61), at('nvme Composite', 70)]), 61);
  assert.equal(processorHeat([at('k10temp Tctl', 44)]), 44);
  // Windows only knows zones of the firmware.
  assert.equal(processorHeat([at('thermal zone GFXZ', 80), at('thermal zone TZ00', 58), at('nvme Composite', 70)]), 58);
});

test('no sensor of the processor is no temperature, not zero', () => {
  assert.equal(processorHeat([at('nvme Composite', 40), at('r8169 temp1', 55)]), null);
});

test('the hottest disk, and the limit of the graphics card', () => {
  const sensors = [at('nvme Composite', 40), at('drivetemp WD Red', 47), at('k10temp Tctl', 61), { ...at('amdgpu edge', 50), critical: 95 }];
  assert.equal(diskSensor(sensors)?.celsius, 47);
  assert.equal(diskSensor([at('k10temp Tctl', 61)]), null);
  assert.equal(graphicsLimit(sensors), 95);
});

test('a temperature is near its limit from ten degrees below it', () => {
  assert.deepEqual([84.9, 85, 94.9, 95].map((celsius) => nearLimit(celsius, 95)), [undefined, 'warning', 'warning', 'critical']);
  assert.equal(nearLimit(120, null), undefined);
});

test('sensors have plain names, and unknown ones their label', () => {
  const names = {
    'k10temp Tctl': 'Processor',
    'k10temp Tccd1': 'Processor, die 1',
    'coretemp Core 3': 'Processor, core 3',
    'cpu-thermal': 'Processor',
    'nvme Composite HFM512GD3JX013N': 'SSD',
    'nvme Sensor 1 HFM512GD3JX013N': 'SSD, sensor 1',
    'drivetemp WD Red': 'Disk',
    'nvme Composite': 'SSD',
    'nvme Sensor 2': 'SSD, sensor 2',
    'spd5118 temp1 #2': 'Memory 2',
    'amdgpu junction': 'Graphics card, hottest spot',
    'iwlwifi_1 temp1': 'Wi-Fi',
    'mt7921_phy0 temp1': 'Wi-Fi',
    'r8169_0_300:00 temp1': 'Network card',
    'acpitz temp1': 'Mainboard',
    'nct6799 SYSTIN #2': 'Mainboard 2',
    'nct6799 AUXTIN0': 'Mainboard, AUXTIN0',
    'thermal zone TZ00': 'Around the processor',
    'thermal zone GFXZ': 'Graphics card',
    'coretemp P-Core 2': 'Processor, P-core 2',
    'nvidia GPU Core': 'Graphics card',
    'nvidia GPU Hot Spot': 'Graphics card, Hot Spot',
    'PMU tdie1': 'PMU tdie1',
  };
  assert.deepEqual(Object.keys(names).map(sensorName), Object.values(names));
});

test('two sensors never get the same name', () => {
  assert.deepEqual([...sensorNames(['k10temp Tctl', 'k10temp Tdie', 'nvme Composite']).values()], ['k10temp Tctl', 'k10temp Tdie', 'SSD']);
  const labels = ['nvme Composite WD Black', 'nvme Composite HFM512GD3JX013N', 'nvme Composite WD Black #2', 'acpitz temp1', 'acpitz temp2'];
  assert.deepEqual([...sensorNames(labels).values()], ['SSD, WD Black', 'SSD, HFM512GD3JX013N', 'SSD 2', 'Mainboard, sensor 1', 'Mainboard, sensor 2']);
});

test('fans are named after what they cool, and no two are called the same', () => {
  const names = (...labels: string[]) => [...fanNames(labels).values()];
  assert.deepEqual(names('asus cpu_fan', 'asus gpu_fan'), ['Processor fan', 'Graphics card fan']);
  assert.deepEqual(names('nct6798 CPU Fan', 'nct6798 fan2', 'amdgpu fan1', 'amdgpu fan1 2'), ['Processor fan', 'Fan 2', 'Graphics card fan', 'Graphics card fan 2']);
  assert.deepEqual(names('nct6798 fan1', 'thinkpad fan1', 'nct6798 Pump'), ['nct6798 fan1', 'thinkpad fan1', 'Fan, nct6798 Pump']);
});

test('a scale of temperatures reaches past the limit, and starts at 30 °C or below', () => {
  assert.deepEqual(around(100, [50, 60]), { top: 110, bottom: 30 });
  assert.deepEqual(around(null, [95, 12]), { top: 100, bottom: 10 });
  assert.deepEqual(around(null, []), { top: 90, bottom: 30 });
});

test('where only one sensor has room, it is that of the processor, unless another is close to its limit', () => {
  const processor = { label: 'k10temp Tctl', celsius: 61, critical: 95 };
  const disk = (celsius: number) => ({ label: 'nvme Composite', celsius, critical: 82 });
  assert.equal(mainSensor([disk(55), processor])?.label, 'k10temp Tctl');
  assert.equal(mainSensor([processor, disk(75)])?.label, 'nvme Composite');
  // Without one of the processor, the nearest to its limit.
  assert.equal(mainSensor([{ label: 'acpitz temp1', celsius: 40, critical: null }, disk(50)])?.label, 'nvme Composite');
  assert.equal(mainSensor([]), null);
});
