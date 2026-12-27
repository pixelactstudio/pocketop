import { useStaticSearch } from "fumadocs-core/search/client";
import {
  SearchDialog,
  SearchDialogClose,
  SearchDialogContent,
  SearchDialogHeader,
  SearchDialogIcon,
  SearchDialogInput,
  SearchDialogList,
  SearchDialogOverlay,
  type SharedProps,
} from "fumadocs-ui/components/dialog/search";

/** Downloads the index of all pages once, and searches in the browser. */
export function StaticSearch(props: SharedProps) {
  const search = useStaticSearch();
  return (
    <SearchDialog {...search} {...props}>
      <SearchDialogOverlay />
      {/* The results show what was typed, which no recording may have. */}
      <SearchDialogContent className="ph-no-capture">
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput />
          <SearchDialogClose />
        </SearchDialogHeader>
        <SearchDialogList />
      </SearchDialogContent>
    </SearchDialog>
  );
}
