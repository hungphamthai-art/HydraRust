import { Focusable, ModalRoot } from "@decky/ui";

import type { Whole } from "./data";
import { Art, List, ListRow, Text } from "./kit";
import { Styles } from "./theme";

/** One game out of many, for what is done to a single one. */
export function GameList({ title, list, choose, closeModal }: { title: string; list: Whole[]; choose: (game: Whole) => void; closeModal?: () => void }) {
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className="gh" style={{ padding: 0 }}>
        <Text size={18} bold wrap>
          {title}
        </Text>
        <Focusable style={{ maxHeight: "60vh", overflowY: "auto" }}>
          <List>
            {list.map((game) => (
              <ListRow
                key={game.key}
                left={<Art title={game.title} steam={game.steam} shape="small" style={{ width: "72px", height: "34px", borderRadius: "6px", fontSize: "12px" }} />}
                title={game.title}
                open={() => {
                  closeModal?.();
                  choose(game);
                }}
              />
            ))}
          </List>
        </Focusable>
        {!list.length && <Text wrap>Chưa có game nào.</Text>}
      </div>
    </ModalRoot>
  );
}
