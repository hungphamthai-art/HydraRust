using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using System.Web.Script.Serialization;

public class Entry {
 public string relative,hash,portable,userId;
 public long size;
}
public class Save {
 public string game,id,title,system,deviceName;
 public long createdMs;
 public bool packed;
 public int format;
 public Entry[] files;
 public override string ToString(){
  return title+"  •  "+deviceName+"  •  "+new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc).AddMilliseconds(createdMs).ToLocalTime().ToString("dd/MM/yyyy HH:mm")+"  •  "+files.Length+" file";
 }
}
public class Item {public string path,oldHash,newHash; public long size;}
public class Receipt {public string title,root,exe,version; public Item[] items;}
class SaveLearn:Form {
 static string C(params string[] parts){return Path.Combine(parts);}
 static string home=Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
 static string hub=C(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"gamehub","sync");
 static string vault=C(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"GameHub-SaveLearn");
 static JavaScriptSerializer json=new JavaScriptSerializer{MaxJsonLength=8388608};
 static void Need(bool ok,string reason){if(!ok)throw new InvalidOperationException(reason);}
 static string Hash(string path){
  using(var f=File.OpenRead(path))using(var a=SHA256.Create())return BitConverter.ToString(a.ComputeHash(f)).Replace("-","").ToLowerInvariant();
 }
 static void Check(string path){
  string p=Path.GetFullPath(path);
  Need(Path.IsPathRooted(path)&&!p.StartsWith(@"\\")&&p.Substring(Math.Min(p.Length,2)).IndexOf(':')<0,"Chỉ dùng thư mục cục bộ.");
  while(p!=null){Need((File.GetAttributes(p)&FileAttributes.ReparsePoint)==0,"Không hỗ trợ thư mục liên kết hoặc file chỉ có trên cloud.");p=Path.GetDirectoryName(p);}
 }
 static void Copy(string a,string b){
  using(var f=File.OpenRead(a))using(var o=new FileStream(b,FileMode.CreateNew,FileAccess.Write,FileShare.None)){f.CopyTo(o);o.Flush(true);}
 }
 static void Write(string name,object o){
  byte[] b=Encoding.UTF8.GetBytes(json.Serialize(o));
  using(var f=new FileStream(name,FileMode.CreateNew,FileAccess.Write,FileShare.None)){f.Write(b,0,b.Length);f.Flush(true);}
 }
 static bool Device(string n){
  return Regex.IsMatch(Path.GetFileName(n),@"^(remotecache\.vdf|(?:graphics|video|settings|options|input|config|keybinds)\..+|.*\.(?:ini|cfg|log|tmp|dmp))$",RegexOptions.IgnoreCase);
 }
 static bool Core(string n){
  string x=Path.GetFileName(n);
  return !Regex.IsMatch(x,"settings|graphics|config|shader|cache|achievement|ER0000",RegexOptions.IgnoreCase)&&Regex.IsMatch(x,@"(\.(sav|save|bin|dat|slot|bak|profile|saveslot)$|^(savegame|savedata|slot|autosave|checkpoint)[0-9_-]*$)",RegexOptions.IgnoreCase);
 }
 static Dictionary<string,string> Scan(string root){
  Check(root);
  Need(root.Length>3&&!root.Equals(home,StringComparison.OrdinalIgnoreCase),"Hãy chọn riêng thư mục save của game.");
  var q=new Stack<string>();q.Push(root);
  var files=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
  long total=0;int count=0;
  while(q.Count>0){
   var d=q.Pop();
   foreach(var p in Directory.EnumerateFileSystemEntries(d)){
    Need(++count<5000,"Vùng dò quá lớn. Chọn thư mục con của game.");
    Check(p);
    if(Directory.Exists(p)){q.Push(p);continue;}
    if(Device(p))continue;
    total+=new FileInfo(p).Length;
    Need(total<=536870912,"Vùng dò vượt 512 MiB. Chọn thư mục hẹp hơn.");
    files.Add(p,Hash(p));
   }
  }
  return files;
 }
 static bool Child(string file,string folder){
  return file.StartsWith(folder.TrimEnd(Path.DirectorySeparatorChar)+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase);
 }
 static string Rel(string p,string root){return p.Substring(root.TrimEnd(Path.DirectorySeparatorChar).Length+1).Replace('\\','/');}
 static Entry[] Payload(Save s){
  var fs=s.files.Where(x=>!Device(x.relative)).ToArray();
  Need(fs.Length>0&&fs.Length<=256&&fs.Select(x=>x.portable+"|"+x.userId).Distinct().Count()==1,"Cần một bộ save duy nhất, tối đa 256 file.");
  foreach(var x in fs){
   Need(Core(x.relative)&&Regex.IsMatch(x.hash,"^[a-f0-9]{64}$")&&x.size>0&&x.size<=536870912&&!x.relative.Contains("\\")&&!x.relative.Contains(":")&&x.relative.Split('/').All(k=>k.Length>0&&k!="."&&k!=".."),"File chưa hỗ trợ hoặc thiếu dữ liệu: "+x.relative);
  }
  Need(fs.Sum(x=>x.size)<=536870912&&fs.Any(x=>Regex.IsMatch(Path.GetFileName(x.relative),@"save|slot|progress|checkpoint|\.sav$",RegexOptions.IgnoreCase)),"Chưa xác nhận bộ save hoặc quá 512 MiB.");
  return fs;
 }
 static Receipt Plan(Save s,string root,string exe,Dictionary<string,string> before,Dictionary<string,string> now){
  var fs=Payload(s);
  var changed=now.Keys.Where(p=>!before.ContainsKey(p)||before[p]!=now[p]).ToArray();
  Need(changed.Length>0,"Không thấy thay đổi nội dung. Hãy lưu vào slot trống rồi thoát game.");
  Need(before.Keys.All(p=>now.ContainsKey(p)),"Có file bị xóa. Hãy dò lại từ đầu.");
  Need(fs.SelectMany(x=>x.relative.Split('/').Reverse().Skip(1)).Where(x=>Regex.IsMatch(x,@"^[1-9]\d{3,19}$")).Distinct().Count()<=1,"Bản nguồn có nhiều ID. Chưa thay gì.");
  var possibilities=new List<Receipt>();
  for(int trim=0;trim<=3;trim++){
   var prefix=fs[0].relative.Split('/').Take(trim).ToArray();
   if(trim>0&&(prefix.Length!=trim||!Regex.IsMatch(prefix.Last(),@"^([1-9]\d{3,19}|savedata|savegames|saves|save)$",RegexOptions.IgnoreCase)))continue;
   string top=trim==0?"":String.Join("/",prefix)+"/";
   if(fs.Any(f=>!f.relative.StartsWith(top,StringComparison.Ordinal)))continue;
   var names=fs.Select(f=>f.relative.Substring(top.Length)).ToArray();
   if(names.Distinct(StringComparer.OrdinalIgnoreCase).Count()!=fs.Length)continue;
   for(string folder=Path.GetDirectoryName(changed[0]);folder!=null&&(folder==root||Child(folder,root));folder=Path.GetDirectoryName(folder)){
    if(!changed.All(p=>Child(p,folder)))continue;
    var targets=now.Keys.Where(p=>Child(p,folder)).ToArray();
    if(targets.Length!=fs.Length||!targets.All(Core))continue;
    var items=new List<Item>();
    for(int i=0;i<fs.Length;i++){
     var f=fs[i];
     string dest=targets.FirstOrDefault(t=>String.Equals(Rel(t,folder),names[i],StringComparison.OrdinalIgnoreCase));
     if(dest==null)break;
     items.Add(new Item{path=dest,oldHash=now[dest],newHash=f.hash,size=f.size});
    }
    if(items.Count==fs.Length&&!possibilities.Any(a=>a.items.Select(x=>x.path).SequenceEqual(items.Select(x=>x.path))))
      possibilities.Add(new Receipt{root=folder,exe=exe,title=s.title,version=s.id,items=items.ToArray()});
   }
  }
  Need(possibilities.Count==1,"Không có đích duy nhất khớp đủ slot và tên file. Chưa thay gì.");
  return possibilities[0];
 }
 static void Idle(string exe){
  if(exe=="SaveLearnSampleGame.exe" && selfTesting)return;
  foreach(string n in new[]{"Game Hub","GameHub",Path.GetFileNameWithoutExtension(exe)}){
   var ps=Process.GetProcessesByName(n);
   foreach(var p in ps)p.Dispose();
   Need(ps.Length==0,"Hãy thoát hẳn "+n+" (kể cả khay hệ thống) rồi thử lại.");
  }
 }
 static void Fetch(Receipt r,string work,bool packed,string bin){
  var files=r.items.Where(i=>i.oldHash!=i.newHash).GroupBy(i=>i.newHash).Select(g=>g.First()).ToArray();
  string ext=packed?".gz":"";
  var missing=files.Where(i=>!File.Exists(C(hub,"near-blobs",i.newHash+ext))).Select(i=>i.newHash+ext).ToArray();
  if(missing.Length>0){
   Need(File.Exists(bin)&&File.Exists(C(hub,"rclone.conf")),"Cần rclone.exe đi kèm Game Hub và Drive đã đăng nhập.");
   File.WriteAllLines(C(work,"list.txt"),missing,Encoding.ASCII);
   var psi=new ProcessStartInfo(bin,"--config \""+C(hub,"rclone.conf")+"\" copy gamehub:GameHub/blobs . --files-from-raw list.txt --no-traverse --retries 2 --transfers 4"){WorkingDirectory=work,UseShellExecute=false,CreateNoWindow=true};
   using(var p=Process.Start(psi)){
    if(!p.WaitForExit(240000)){p.Kill();throw new Exception("Hết thời gian tải từ Drive.");}
    Need(p.ExitCode==0,"Không tải được từ Drive. Kiểm tra mạng và tài khoản.");
   }
  }
  foreach(var i in files){
   string name=i.newHash+ext,source=C(hub,"near-blobs",name);
   if(!File.Exists(source))source=C(work,name);
   string dest=C(work,"new-"+i.newHash);
   using(var f=File.OpenRead(source))
   using(Stream input=packed?(Stream)new GZipStream(f,CompressionMode.Decompress):f)
   using(var o=new FileStream(dest,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
    var b=new byte[262144];long left=i.size;
    while(left>0){int n=input.Read(b,0,(int)Math.Min(left,b.Length));Need(n>0,"Thiếu dữ liệu.");o.Write(b,0,n);left-=n;}
    Need(input.ReadByte()==-1,"Sai dung lượng.");o.Flush(true);
   }
   Need(Hash(dest)==i.newHash,"Sai mã kiểm tra file nguồn.");
  }
 }
 static void Apply(Receipt r,string work,bool undo){
  Idle(r.exe);
  Need(r.items.Length>0&&r.items.Length<=256,"Sai biên nhận.");
  var current=Scan(r.root);
  Need(current.Count==r.items.Length&&r.items.Select(x=>x.path).Distinct(StringComparer.OrdinalIgnoreCase).Count()==current.Count,"Danh sách file đã đổi.");
  foreach(var i in r.items){
   Need(Child(i.path,r.root)&&Core(i.path)&&Regex.IsMatch(i.oldHash+i.newHash,"^[0-9a-f]{128}$")&&current.ContainsKey(i.path),"Đường dẫn không khớp.");
   Need(current[i.path]==i.oldHash||(undo&&current[i.path]==i.newHash),"Có tiến độ khác. Đã dừng để bảo vệ save.");
   var old=C(work,"old-"+i.oldHash);
   if(!undo&&!File.Exists(old))Copy(i.path,old);
   Need(Hash(old)==i.oldHash,"Bản sao lưu chưa được xác minh.");
  }
  if(!undo)Write(C(work,"restore.json"),r);
  foreach(var i in r.items){
   string next=undo?i.oldHash:i.newHash;
   if(current[i.path]==next)continue;
   string temp=C(Path.GetDirectoryName(i.path),".savelearn-"+Guid.NewGuid().ToString("N")+".tmp");
   try{
    Copy(C(work,(undo?"old-":"new-")+next),temp);
    Check(i.path);Idle(r.exe);
    Need(Hash(temp)==next&&Hash(i.path)==current[i.path],"File vừa thay đổi. Dừng chép.");
    File.Replace(temp,i.path,null);
   }finally{if(File.Exists(temp))File.Delete(temp);}
  }
  foreach(var i in r.items)Need(Hash(i.path)==(undo?i.oldHash:i.newHash),"Cần kiểm tra lại file đích.");
  Write(C(work,(undo?"undo-":"done-")+Guid.NewGuid().ToString("N")+".json"),r);
 }
 ComboBox versions=new ComboBox();
 TextBox report=new TextBox();
 Button preview,apply;
 Dictionary<string,string> before;
 string root,exe,bin;
 Receipt plan;
 Save selected;
 Button Btn(string title,int y,int x,int width,Action action){
  var b=new Button{Text=title,Top=y,Left=x,Width=width,Height=42,FlatStyle=FlatStyle.Flat,BackColor=Color.FromArgb(32,64,91),ForeColor=Color.White};
  b.Click+=delegate{try{action();}catch(Exception e){Error(e.Message);}};
  Controls.Add(b);return b;
 }
 void Error(string msg){MessageBox.Show(this,msg,"SaveLearn",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
 void Work(Action action,Action done){
  Enabled=false;UseWaitCursor=true;
  ThreadPool.QueueUserWorkItem(delegate{
   string error=null;
   try{action();}catch(Exception e){error=e.Message;}
   BeginInvoke(new Action(delegate{
    Enabled=true;UseWaitCursor=false;
    if(error!=null){report.Text=error+"\r\nNếu đã bắt đầu thay file, kiểm tra mục Hoàn tác.";Error(error);}
    else done();
   }));
  });
 }
 string Pick(string title,string filter,string dir){
  using(var f=new OpenFileDialog{Title=title,Filter=filter,InitialDirectory=dir,RestoreDirectory=true}){
   return f.ShowDialog(this)==DialogResult.OK?f.FileName:null;
  }
 }
 void Reload(){
  versions.Items.Clear();ResetPlan();
  var list=new List<Save>();
  string cache=C(hub,"cloud","versions");
  if(Directory.Exists(cache))foreach(string game in Directory.GetDirectories(cache)){
   string dir=C(game,"windows");
   if(!Directory.Exists(dir))continue;
   foreach(string path in Directory.GetFiles(dir,"*.json")){
    try{
     if(new FileInfo(path).Length>8388608)continue;
     Save v=json.Deserialize<Save>(File.ReadAllText(path));
     if(v.format==1&&v.system=="windows"&&v.game==Path.GetFileName(game)&&v.id==Path.GetFileNameWithoutExtension(path)&&v.files!=null&&v.files.Length>0&&v.createdMs>0&&v.createdMs<253402300800000L)list.Add(v);
    }catch(Exception){continue;}
   }
  }
  foreach(var s in list.OrderByDescending(v=>v.createdMs))versions.Items.Add(s);
  report.Text=list.Count==0?"Chưa có lịch sử Windows/Proton. Kiểm tra kết nối Drive trong Game Hub và giữ bản dự phòng trước khi đồng bộ.\r\n"+cache:"Chọn đúng bản nguồn theo tên game, máy và ngày lưu.\r\nĐóng Game Hub cả ở khay hệ thống. Chọn EXE thực của game và thư mục save chung chứa các ID.\r\nKhông chọn thư mục cài game hay toàn ổ đĩa.";
 }
 void ResetPlan(){plan=null;before=null;preview.Enabled=false;apply.Enabled=false;}
 void BeginLearn(){
  ResetPlan();
  selected=versions.SelectedItem as Save;
  Need(selected!=null,"Chọn bản nguồn trước.");Payload(selected);
  exe=Pick("Chọn EXE thực của game, không chọn launcher","Game (*.exe)|*.exe",home);
  if(exe==null)return;
  Idle(exe);
  using(var dlg=new FolderBrowserDialog{Description="Chọn thư mục save của riêng game, có thể chứa nhiều ID.",ShowNewFolderButton=false}){
   var tlou=C(home,"Saved Games","The Last of Us Part I","users");
   if(selected.game=="39c0f07f-2d30-5efc-8a7f-36ff59334de1"&&Directory.Exists(tlou))dlg.SelectedPath=tlou;
   if(dlg.ShowDialog(this)!=DialogResult.OK)return;
   root=dlg.SelectedPath;
  }
  report.Text="Đang ghi nhận các file trước phiên chơi…";
  Work(delegate{before=Scan(root);},delegate{
   preview.Enabled=true;report.Text="Đã ghi nhận "+before.Count+" file. Mở game từ bên ngoài Game Hub. Chỉ lưu thử vào slot trống nếu an toàn, rồi thoát hẳn. Bấm 2 để so sánh.\r\n"+root;
  });
 }
 void Preview(){
  apply.Enabled=false;plan=null;
  Work(delegate{
   Idle(exe);var a=Scan(root);Thread.Sleep(1300);Idle(exe);var b=Scan(root);
   Need(a.Count==b.Count&&a.All(x=>b.ContainsKey(x.Key)&&b[x.Key]==x.Value),"Game vẫn đang ghi. Hãy đợi rồi kiểm tra lại.");
   plan=Plan(selected,root,exe,before,b);
  },delegate{
   int changed=plan.items.Count(i=>i.oldHash!=i.newHash);
   report.Text=selected+"\r\nĐích: "+plan.root+"\r\n"+(changed==0?"Các file đã giống nhau. Không cần chép.":"Sẽ thay "+changed+" file. Kiểm tra đúng tài khoản và phiên bản game.")+"\r\n"+String.Join("\r\n",plan.items.Where(i=>i.oldHash!=i.newHash).Select(i=>Rel(i.path,plan.root)));
   apply.Enabled=changed>0;
  });
 }
 void Restore(){
  Need(plan!=null,"Kiểm tra lại trước khi chép.");Idle(exe);
  if(plan.items.Any(i=>i.newHash!=i.oldHash&&!File.Exists(C(hub,"near-blobs",i.newHash+(selected.packed?".gz":""))))){
   bin=C(AppDomain.CurrentDomain.BaseDirectory,"rclone.exe");
   if(!File.Exists(bin)||!File.Exists(C(AppDomain.CurrentDomain.BaseDirectory,"Game Hub.exe")))bin=Pick("Chọn rclone.exe trong thư mục Game Hub Windows","Game Hub |rclone.exe",AppDomain.CurrentDomain.BaseDirectory);
   if(bin==null)return;
   Need(File.Exists(C(Path.GetDirectoryName(bin),"Game Hub.exe"))&&String.Equals(Path.GetFileName(bin),"rclone.exe",StringComparison.OrdinalIgnoreCase),"Hãy chọn rclone.exe chính thức nằm cạnh Game Hub.exe.");
  }
  if(MessageBox.Show(this,"Đã đóng game, đúng người chơi và phiên bản tương thích?\r\n"+selected+"\r\n→ "+plan.root+"\r\nSẽ sao lưu rồi thay các file đã xem.","Xác nhận khôi phục",MessageBoxButtons.YesNo,MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
  string work=C(vault,DateTime.Now.ToString("yyyyMMdd-HHmmss")+"-"+Guid.NewGuid().ToString("N").Substring(0,8));
  Directory.CreateDirectory(work);
  report.Text="Đang kiểm tra dữ liệu. Không mở game hoặc Game Hub trong lúc này.\r\n"+work;
  Work(delegate{Fetch(plan,work,selected.packed,bin);Apply(plan,work,false);},delegate{
   ResetPlan();report.Text="Đã xác minh nội dung file. Mở Load Game kiểm tra trước khi đồng bộ.\r\nBản dự phòng: "+work;
  });
 }
 void Undo(){
  var path=Pick("Chọn restore.json của lượt cần hoàn tác","Biên nhận |restore.json",vault);
  if(path==null)return;
  Check(path);Need(Child(path,vault),"Chỉ dùng biên nhận trong thư mục sao lưu.");
  var r=json.Deserialize<Receipt>(File.ReadAllText(path));
  if(MessageBox.Show(this,"Trả lại file trước khi chép?\r\n"+r.title+"\r\n"+r.root,"Hoàn tác",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
  Work(delegate{Apply(r,Path.GetDirectoryName(path),true);},delegate{ResetPlan();report.Text="Đã hoàn tác và xác minh file gốc.";});
 }
 public SaveLearn(){
  Text="Game Hub   /   SaveLearn    •    Windows x64    /    2.0.2 thử nghiệm";
  Font=new Font("Segoe UI",10);BackColor=Color.FromArgb(16,25,38);ForeColor=Color.White;
  StartPosition=FormStartPosition.CenterScreen;ClientSize=new Size(790,490);FormBorderStyle=FormBorderStyle.FixedSingle;MaximizeBox=false;
  Controls.Add(new Label{Text="KHÔI PHỤC SAVE    /    GPD  →  PC",Left=22,Top=19,Width=740,Height=38,Font=new Font("Segoe UI",15,FontStyle.Bold)});
  versions.SetBounds(22,70,746,30);versions.DropDownStyle=ComboBoxStyle.DropDownList;versions.DropDownWidth=950;Controls.Add(versions);
  Btn("1   Học vị trí",116,22,225,BeginLearn);
  preview=Btn("2   Kiểm tra sau khi thoát",116,257,255,Preview);
  apply=Btn("3   Sao lưu và chép",116,522,246,Restore);
  report.SetBounds(22,175,746,216);report.Multiline=true;report.ReadOnly=true;report.ScrollBars=ScrollBars.Vertical;report.BackColor=Color.FromArgb(23,37,54);report.ForeColor=Color.FromArgb(209,233,249);Controls.Add(report);
  Btn("Nạp lại lịch sử",410,22,225,Reload);
  Btn("Mở bản dự phòng",410,257,255,delegate{Process.Start("explorer.exe","\""+vault+"\"");});
  Btn("Hoàn tác",410,522,246,Undo);
  versions.SelectedIndexChanged+=delegate{ResetPlan();};FormClosing+=delegate(object o,FormClosingEventArgs e){if(!Enabled)e.Cancel=true;};
  Directory.CreateDirectory(vault);Reload();
 }
 static bool selfTesting=true;
 static void SelfTest(){
  string tmp=C(Path.GetTempPath(),"SaveLearn-"+Guid.NewGuid().ToString("N"));
  string root=C(tmp,"users"),id=C(root,"678813054","savedata"),work=C(tmp,"backup");
  Directory.CreateDirectory(id); Directory.CreateDirectory(work);
  try{
   string slot=C(id,"slot1.sav"),cfg=C(id,"graphics.ini");
   File.WriteAllText(cfg,"1080p"); File.WriteAllText(slot,"initial");
   var before=Scan(root);
   File.WriteAllText(slot,"test");
   string test=C(tmp,"pc");
   File.WriteAllText(test,"progress");
   string h=Hash(test);
   var source=new Save{title="Sample",id="sample",files=new[]{new Entry{relative="1638/savedata/slot1.sav",hash=h,size=new FileInfo(test).Length}}};
   var r=Plan(source,root,"SaveLearnSampleGame.exe",before,Scan(root));
   Need(r.items.Length==1&&r.items[0].path==slot,"Test ID");
   Copy(test,C(work,"new-"+h));
   Apply(r,work,false);
   Need(Hash(slot)==h&&File.ReadAllText(cfg)=="1080p","Test copy");
   var read=json.Deserialize<Receipt>(File.ReadAllText(C(work,"restore.json")));
   File.WriteAllText(slot,"later");
   bool blocked=false;
   try{Apply(read,work,true);}catch(InvalidOperationException){blocked=true;}
   Need(blocked&&File.ReadAllText(slot)=="later","Test conflict");
   File.WriteAllText(slot,"progress");
   Apply(read,work,true);
   Need(File.ReadAllText(slot)=="test","Test undo");
  }finally{Directory.Delete(tmp,true);}
 }
 [STAThread] static void Main(string[] args){
  if(args.Length==1 && args[0]=="--self-test"){
   try{ SelfTest(); } catch(Exception e){ Console.Error.WriteLine(e); Environment.ExitCode=1; }
   return;
  }
  bool first;
  using(var gate=new Mutex(true,@"Local\GameHubSaveLearn202",out first)){
   if(!first)return;
   Application.EnableVisualStyles();
   try{SelfTest();selfTesting=false;Application.Run(new SaveLearn());}catch(Exception e){MessageBox.Show(e.Message);}
  }
 }
}
