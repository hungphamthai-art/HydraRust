import { Focusable, ModalRoot, Spinner, TextField, staticClasses } from "@decky/ui";
import { GoButton as DialogButton } from "./busy";
import { useEffect, useState } from "react";

import { callable } from "./calls";
import { chooseNumber } from "./data";
import { Art } from "./kit";
import { explain, minor } from "./shared";

type Found = { id: number; name: string }[];
const search = callable<[text: string], Found | { error: string }>("search_steam");

/** Which game of Steam's store this one is: its pictures and achievements
 * come from there. */
export function PickGame({ title, closeModal }: { title: string; closeModal?: () => void }) {
  const [text, setText] = useState(title);
  const [list, setList] = useState<Found>();
  const [problem, setProblem] = useState("");
  const look = async () => {
    setList(undefined);
    setProblem("");
    const answer = await search(text).catch((error) => ({ error: String(error) }));
    if (Array.isArray(answer)) {
      setList(answer);
      if (!answer.length) setProblem("Không thấy game nào. Thử tên tiếng Anh ngắn hơn.");
    } else {
      setList([]);
      setProblem(answer.error.startsWith("offline") ? "Không vào được Steam. Xem lại mạng." : explain(answer.error));
    }
  };
  useEffect(() => {
    look();
  }, []);
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{title} là game nào?</div>
      <TextField label="Tên game" value={text} onChange={(event) => setText(event.target.value)} />
      <DialogButton style={{ margin: "8px 0 12px" }} onClick={look}>
        Tìm
      </DialogButton>
      {!list && <Spinner style={{ height: "2em" }} />}
      {problem && <div style={minor}>{problem}</div>}
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
        {(list ?? []).map((one) => (
          <DialogButton
            key={one.id}
            style={{ display: "flex", alignItems: "center", gap: "12px", textAlign: "left" }}
            onClick={async () => {
              await chooseNumber(title, one.id);
              closeModal?.();
            }}
          >
            <Art title={one.name} steam={one.id} shape="small" style={{ width: "92px", height: "43px", borderRadius: "5px" }} />
            {one.name}
          </DialogButton>
        ))}
      </Focusable>
    </ModalRoot>
  );
}
