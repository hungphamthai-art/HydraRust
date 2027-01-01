import { LuMonitor, LuMonitorUp, LuBarChart3, LuBrush, LuFolderOpen, LuGem, LuHistory, LuLanguages, LuPackage, LuRefreshCw, LuStethoscope } from "react-icons/lu";
import { showModal } from "@decky/ui";

import { games, state } from "./data";
import { openAllDiagnosis } from "./diagnose";
import { GREEN, AMBER, List, Nav, VIOLET } from "./kit";
import type { Go } from "./parts";
import { openRuntimes } from "./runtimes";
import { ScanCard } from "./scan";
import { offers } from "./viet";
import { GameList } from "./gamelist";

/** What takes care of the device and the games on it. */
export function Tools({ go }: { go: Go }) {
  return (
    <>
      <List>
        {state.settings.graphics !== false && <Nav icon={<LuMonitorUp />} title="Đồ họa & Frame Gen" text="XeMFG, MAKO cho từng game" open={() => go({ name: "graphics" })} />}
        <Nav icon={<LuMonitor />} title="Remote PC" text="Chơi game trên PC qua Moonlight" open={() => go({ name: "remote" })} />
        <Nav icon={<LuFolderOpen />} title="Quản lý file" text="Sao chép, di chuyển, giải nén, chọn EXE" open={() => go({ name: "files" })} />
        <Nav icon={<LuBrush />} color={GREEN} title="Dọn dung lượng" text="File tạm, shader cache, prefix cũ" open={() => go({ name: "clean" })} />
        <Nav
          icon={<LuPackage />}
          color={AMBER}
          title="Quản lý runtime"
          text="Visual C++, DirectX, .NET cho từng game"
          open={() => showModal(<GameList title="Cài cho game nào?" list={games().filter((game) => game.shortcut || game.steams)} choose={openRuntimes} />)}
        />
        <Nav icon={<LuLanguages />} color={VIOLET} title="Việt hoá" text="Cài hoặc gỡ gói ngôn ngữ" badge={offers().length} open={() => go({ name: "viet" })} />
      </List>
      <List>
        <Nav icon={<LuBarChart3 />} title="Thống kê" text="Giờ chơi, thiết bị, dung lượng" open={() => go({ name: "stats" })} />
        <Nav icon={<LuHistory />} title="Lịch sử hoạt động" text="Phiên chơi và các lần đồng bộ" open={() => go({ name: "timeline" })} />
        <Nav icon={<LuGem />} color={AMBER} title="Dấu ấn" text="Thử thách trên toàn bộ sưu tập" open={() => go({ name: "marks" })} />
      </List>
      <List>
        <Nav icon={<LuStethoscope />} title="Game Doctor" text="Benchmark, SHA-256, thử cúp" open={() => go({name:"lab"})} />
        <Nav icon={<LuStethoscope />} color={GREEN} title="Chẩn đoán tất cả game" text="Kiểm tra và gửi báo cáo lên Drive" open={openAllDiagnosis} />
        <Nav icon={<LuRefreshCw />} title="Nguồn đọc thành tựu" text="Game nào đọc được, sao lưu thành tựu" open={() => go({ name: "trophy-tools" })} />
      </List>
      <ScanCard />
    </>
  );
}
