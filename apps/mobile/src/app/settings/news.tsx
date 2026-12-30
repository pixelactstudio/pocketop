// All that was new, as a list. What has a picture opens it.
import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import { date } from '@pocketop/client/format.ts';

import { NEWS, timeOf } from '@/lib/news';
import { isNightly } from '@/lib/update';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { useGoBack } from '@/ui/choosing';
import { Page } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { space } from '@/ui/theme';
import { INSTALLED } from '@/update';

export default function WhatIsNew() {
  const back = useGoBack();
  const router = useRouter();
  return (
    <Page top={<TopBar title="What is new" onBack={back} />}>
      <Sheet>
        {NEWS.map(({ day, items }, index) => (
          <View key={day}>
            <SectionTitle title={date(timeOf(day))} note={index === 0 && isNightly(INSTALLED) ? 'nightly' : undefined} />
            {items.map((item) => (
              <ListRow
                key={item.title}
                icon={item.icon}
                title={item.title}
                second={item.second}
                lines={2}
                onPress={item.picture && (() => router.push({ pathname: '/news', params: { at: item.picture } }))}
              />
            ))}
          </View>
        ))}
        {back ? (
          <View style={styles.action}>
            <Button label="Got it" onPress={back} />
          </View>
        ) : null}
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({ action: { paddingHorizontal: space.margin } });
