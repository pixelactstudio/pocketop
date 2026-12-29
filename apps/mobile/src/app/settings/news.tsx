// What is new. Opens once by itself after an update, and from the settings.
import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import { date } from '@pocketop/client/format.ts';

import { NEWS, timeOf } from '@/lib/news';
import { isNightly } from '@/lib/update';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { Page } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { space } from '@/ui/theme';
import { INSTALLED } from '@/update';

export default function WhatIsNew() {
  const router = useRouter();
  return (
    <Page top={<TopBar title="What is new" onBack={() => router.back()} />}>
      <Sheet>
        {NEWS.map(({ day, items }, index) => (
          <View key={day}>
            <SectionTitle title={date(timeOf(day))} note={index === 0 && isNightly(INSTALLED) ? 'nightly' : undefined} />
            {items.map((item) => (
              <ListRow key={item.title} {...item} lines={2} />
            ))}
          </View>
        ))}
        <View style={styles.action}>
          <Button label="Got it" onPress={() => router.back()} />
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({ action: { paddingHorizontal: space.margin } });
