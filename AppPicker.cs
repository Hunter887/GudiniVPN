using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Microsoft.Win32;

partial class Gudini {
 static AppPicker appPicker;

 sealed class ProgramEntry {
  public string FileName,Name;
  public bool Running,IconRequested;
  public ImageSource Icon;
  public event Action IconReady;
  public async void LoadIcon(){
   if(IconRequested||testing)return;
   IconRequested=true;
   Icon=await Task.Run(()=>{
    try{
     if(!LocalExe(FileName))return null;
     using(var icon=System.Drawing.Icon.ExtractAssociatedIcon(FileName)){
      if(icon==null)return null;
      var bitmap=System.Windows.Interop.Imaging.CreateBitmapSourceFromHIcon(icon.Handle,Int32Rect.Empty,System.Windows.Media.Imaging.BitmapSizeOptions.FromEmptyOptions());
      bitmap.Freeze();return bitmap;
     }
    }catch(Exception){return null;}
   });
   if(Icon!=null&&IconReady!=null)IconReady();
   IconReady=null;
  }
 }
 static bool LocalExe(string path){
  return !String.IsNullOrEmpty(path)&&path.Length<=512&&path.Length>3&&path[1]==':'&&path[2]=='\\'
   &&path.EndsWith(".exe",StringComparison.OrdinalIgnoreCase)&&new DriveInfo(path.Substring(0,1)).DriveType==DriveType.Fixed&&File.Exists(path);
 }
 static List<ProgramEntry> DiscoverPrograms(){
  var found=new Dictionary<string,ProgramEntry>(StringComparer.OrdinalIgnoreCase);
  var windows=Environment.GetFolderPath(Environment.SpecialFolder.Windows)+"\\";
  Action<string,string,bool> add=(file,label,running)=>{
   try{
    if(String.IsNullOrWhiteSpace(file))return;
    file=Environment.ExpandEnvironmentVariables(file.Trim().Trim('"'));
    if(!LocalExe(file))return;
    file=Path.GetFullPath(file);
    if(file.StartsWith(AppDomain.CurrentDomain.BaseDirectory+"core\\",StringComparison.OrdinalIgnoreCase)
       ||String.Equals(file,System.Reflection.Assembly.GetExecutingAssembly().Location,StringComparison.OrdinalIgnoreCase)
       ||(running&&file.StartsWith(windows,StringComparison.OrdinalIgnoreCase)))return;
    string stem=Path.GetFileNameWithoutExtension(file);
    if(stem.StartsWith("unins",StringComparison.OrdinalIgnoreCase)||stem.Equals("Update",StringComparison.OrdinalIgnoreCase))return;
    ProgramEntry entry;
    if(!found.TryGetValue(file,out entry)){
     found[file]=entry=new ProgramEntry{FileName=file,Name=stem};
     try{var desc=FileVersionInfo.GetVersionInfo(file).FileDescription;if(!String.IsNullOrWhiteSpace(desc))entry.Name=desc.Trim();}catch(Exception){}
    }
    if(!String.IsNullOrEmpty(label))entry.Name=label;
    entry.Running|=running;
   }catch(Exception){} // Inaccessible or stale Windows entry.
  };
  foreach(var view in new[]{RegistryView.Registry64,RegistryView.Registry32})
   foreach(var hive in new[]{RegistryHive.CurrentUser,RegistryHive.LocalMachine}){
    try{
     using(var root=RegistryKey.OpenBaseKey(hive,view))
     using(var apps=root.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\App Paths")){
      if(apps==null)continue;
      foreach(var key in apps.GetSubKeyNames()){
       try{using(var item=apps.OpenSubKey(key))add(item.GetValue(null) as string,null,false);}catch(Exception){}
      }
     }
    }catch(Exception){}
   }
  object shell=null;
  try{
   shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
   var dirs=new Stack<string>();
   foreach(var folder in new[]{Environment.SpecialFolder.Programs,Environment.SpecialFolder.CommonPrograms}){
    var path=Environment.GetFolderPath(folder);
    if(path.Length>2&&path[1]==':'&&new DriveInfo(path.Substring(0,1)).DriveType==DriveType.Fixed)dirs.Push(path);
   }
   while(dirs.Count>0){
    var dir=dirs.Pop();
    try{
     if((File.GetAttributes(dir)&FileAttributes.ReparsePoint)!=0)continue;
     foreach(var child in Directory.GetDirectories(dir))dirs.Push(child);
     foreach(var link in Directory.GetFiles(dir,"*.lnk")){
      object shortcut=null;
      try{
       shortcut=((dynamic)shell).CreateShortcut(link);
       string target=((dynamic)shortcut).TargetPath;
       add(target,Path.GetFileNameWithoutExtension(link),false);
      }catch(Exception){}finally{if(shortcut!=null)Marshal.ReleaseComObject(shortcut);}
     }
    }catch(Exception){}
   }
  }catch(Exception){}finally{if(shell!=null)Marshal.ReleaseComObject(shell);}
  foreach(var proc in Process.GetProcesses()){
   using(proc){try{add(proc.MainModule.FileName,null,true);}catch(Exception){}}
  }
  return found.Values.ToList();
 }

 sealed class AppPicker {
  readonly Grid layer=new Grid{Background=new SolidColorBrush(Raw("#AC070612"))};
  readonly RouteProfile profile=ActiveRoute;
  readonly List<ProgramEntry> programs=new List<ProgramEntry>();
  readonly ProgramList list;
  readonly TextBlock empty=CardText("",14,"#B8AFD4",FontWeights.Normal);
  public readonly TextBlock Status=CardText("",12,"#B8AFD4",FontWeights.Normal);
  public readonly TextBox Search=new TextBox{Background=Brushes.Transparent,BorderThickness=new Thickness(0),Foreground=ColorOf("#F6F4FF"),CaretBrush=ColorOf("#F6F4FF"),VerticalContentAlignment=VerticalAlignment.Center,FontSize=14};
  Button refresh;

  // Materialize controls and request icons only for the visible rows.
  sealed class ProgramList:ListBox {
   public AppPicker Owner;
   protected override void PrepareContainerForItemOverride(DependencyObject container,object item){
    base.PrepareContainerForItemOverride(container,item);
    var li=(ListBoxItem)container;
    li.HorizontalContentAlignment=HorizontalAlignment.Stretch;
    li.Padding=new Thickness(0);li.Focusable=false;
    li.Template=new ControlTemplate(typeof(ListBoxItem)){VisualTree=new FrameworkElementFactory(typeof(ContentPresenter))};
    li.Content=Owner.Row((ProgramEntry)item);
   }
  }
  public AppPicker(){
   list=new ProgramList{Owner=this,Background=Brushes.Transparent,BorderThickness=new Thickness(0)};
   var scrollType=typeof(System.Windows.Controls.Primitives.ScrollBar);
   list.Resources[scrollType]=Find<ScrollViewer>("CardView").Resources[scrollType];
   VirtualizingPanel.SetScrollUnit(list,ScrollUnit.Pixel);
   ScrollViewer.SetHorizontalScrollBarVisibility(list,ScrollBarVisibility.Disabled);
   ScrollViewer.SetVerticalScrollBarVisibility(list,ScrollBarVisibility.Auto);
  }
  static Border Box(UIElement child,string tone,int radius){
   return new Border{Child=child,Background=ColorOf(tone),CornerRadius=new CornerRadius(radius)};
  }
  static void Place(DockPanel parent,UIElement item,Dock side){
   DockPanel.SetDock(item,side);parent.Children.Add(item);
  }
  public void Open(){
   var panel=new DockPanel();
   var frame=Box(panel,"#191726",23);
   frame.MaxWidth=640;frame.MaxHeight=664;frame.Margin=new Thickness(22);frame.Padding=new Thickness(22,20,22,16);
   frame.BorderBrush=ColorOf("#50426B");frame.BorderThickness=new Thickness(1);
   layer.Children.Add(frame);
   var header=new DockPanel{Margin=new Thickness(0,0,0,16)};
   var icon=Glyph("\uE71D",21);icon.Foreground=ColorOf("#CFBBFF");
   var badge=Box(icon,"#30234D",13);badge.Width=badge.Height=44;badge.Margin=new Thickness(0,0,13,0);
   Place(header,badge,Dock.Left);
   var close=RButton("×",Close);close.FontSize=21;close.ToolTip="Закрыть (Esc)";
   Place(header,close,Dock.Right);
   var title=new StackPanel();
   title.Children.Add(CardText("Приложения",21,"#F6F4FF",FontWeights.Bold));
   title.Children.Add(CardText("Авто — по общим правилам   ·   VPN — через туннель   ·   Прямо — без VPN",12,"#B8AFD4",FontWeights.Normal));
   header.Children.Add(title);Place(panel,header,Dock.Top);
   var toolbar=new DockPanel{Margin=new Thickness(0,0,0,10)};
   var manual=RButton("＋  EXE",PickApps,true);manual.ToolTip="Добавить программу через VPN";
   Place(toolbar,manual,Dock.Right);
   refresh=RButton("Обновить",Scan);refresh.ToolTip="Обновить список и статус запущенных программ";
   Place(toolbar,refresh,Dock.Right);
   var field=new DockPanel();
   var lens=Glyph("\uE721",15);lens.Margin=new Thickness(12,0,8,0);lens.Foreground=ColorOf("#B8AFD4");
   Place(field,lens,Dock.Left);
   var placeholder=CardText("Поиск по названию или EXE",13,"#B8AFD4",FontWeights.Normal);placeholder.IsHitTestVisible=false;
   var overlay=new Grid();overlay.Children.Add(Search);overlay.Children.Add(placeholder);
   field.Children.Add(overlay);toolbar.Children.Add(Box(field,"#100E1D",11));
   Search.TextChanged+=(s,e)=>{placeholder.Visibility=Search.Text.Length==0?Visibility.Visible:Visibility.Collapsed;Filter();};
   Place(panel,toolbar,Dock.Top);
   Status.Margin=new Thickness(0,11,0,0);Status.TextWrapping=TextWrapping.Wrap;
   Place(panel,Status,Dock.Bottom);
   var body=new Grid();body.Children.Add(list);empty.HorizontalAlignment=HorizontalAlignment.Center;body.Children.Add(empty);panel.Children.Add(body);
   Panel.SetZIndex(layer,100);
   Find<Grid>("Root").Children.Add(layer);Find<Grid>("Workspace").IsEnabled=false;
   Search.Focus();Scan();
  }
  public void Close(){
   appPicker=null;Find<Grid>("Root").Children.Remove(layer);Find<Grid>("Workspace").IsEnabled=true;
   OpenRouting("main",true);OfferUpdate();
  }
  async void Scan(){
   refresh.IsEnabled=false;
   empty.Text="Ищем приложения…";empty.Visibility=list.Items.Count==0?Visibility.Visible:Visibility.Collapsed;
   try{
    var result=testing?Examples():await Task.Run(()=>DiscoverPrograms());
    if(appPicker!=this)return;
    programs.Clear();programs.AddRange(result);MergeRules();
   }catch(Exception){MergeRules();Status.Text="Не удалось загрузить список. Добавьте программу кнопкой «＋ EXE».";}
   finally{refresh.IsEnabled=true;}
  }
  RouteRule Rule(string path){
   return profile.entries.FirstOrDefault(r=>r.kind=="app"&&String.Equals(path,r.target,StringComparison.OrdinalIgnoreCase));
  }
  public void MergeRules(){
   var known=new HashSet<string>(programs.Select(p=>p.FileName),StringComparer.OrdinalIgnoreCase);
   foreach(var r in profile.entries.Where(r=>r.kind=="app"))
    if(known.Add(r.target))programs.Add(new ProgramEntry{FileName=r.target,Name=Path.GetFileNameWithoutExtension(r.target)});
   var ordered=programs.OrderByDescending(p=>Rule(p.FileName)!=null).ThenByDescending(p=>p.Running).ThenBy(p=>p.Name).ToList();
   programs.Clear();programs.AddRange(ordered);Filter();Summary();
  }
  void Filter(){
   string q=Search.Text.Trim();
   list.ItemsSource=programs.Where(p=>p.Name.IndexOf(q,StringComparison.OrdinalIgnoreCase)>=0||p.FileName.IndexOf(q,StringComparison.OrdinalIgnoreCase)>=0).ToList();
   if(list.Items.Count>0)list.ScrollIntoView(list.Items[0]);
   empty.Text="Ничего не найдено. Добавьте EXE вручную.";
   empty.Visibility=list.Items.Count==0?Visibility.Visible:Visibility.Collapsed;
  }
  void Summary(){
   Status.Text=(!profile.custom?"Режим «Весь ПК». Выбор VPN или «Прямо» включит правила.\n":"")+profile.name+"   ·   Правил для приложений "+profile.entries.Count(r=>r.kind=="app")+"   ·   "+
    (!Net.Tun?"Включите TUN в настройках сети.":"Применятся при следующем подключении TUN.")+
    (Net.Kill?"\nKill Switch блокирует прямые подключения.":"");
  }
  UIElement Row(ProgramEntry program){
   var row=new DockPanel{Margin=new Thickness(3,0,8,0),Height=56};
   var badge=Box(Glyph("\uE7F4",16),"#252137",10);badge.Width=badge.Height=34;badge.Margin=new Thickness(0,0,11,0);
   ((TextBlock)badge.Child).Foreground=ColorOf("#B8AFD4");
   Action show=()=>badge.Child=new Image{Source=program.Icon,Width=24,Height=24};
   if(program.Icon!=null)show();
   else if(!program.IconRequested){program.IconReady+=show;program.LoadIcon();}
   Place(row,badge,Dock.Left);
   var segments=new StackPanel{Orientation=Orientation.Horizontal};
   var bar=Box(segments,"#100E1D",11);bar.Padding=new Thickness(3);bar.VerticalAlignment=VerticalAlignment.Center;
   Place(row,bar,Dock.Right);Buttons(program.FileName,segments);
   var names=new StackPanel{VerticalAlignment=VerticalAlignment.Center,ToolTip=program.FileName,Margin=new Thickness(0,0,10,0)};
   var line=new DockPanel{HorizontalAlignment=HorizontalAlignment.Left};
   if(program.Running){
    var dot=new Border{Width=7,Height=7,CornerRadius=new CornerRadius(4),Background=new SolidColorBrush(Raw("#46DBA2")),Margin=new Thickness(7,0,0,0),ToolTip="Запущено при обновлении списка"};
    Place(line,dot,Dock.Right);
   }
   line.Children.Add(CardText(program.Name,14,"#F6F4FF",FontWeights.SemiBold));
   names.Children.Add(line);
   names.Children.Add(CardText(Path.GetFileName(program.FileName),12,"#B8AFD4",FontWeights.Normal));
   row.Children.Add(names);
   return new Border{Child=row,BorderThickness=new Thickness(0,0,0,1),BorderBrush=ColorOf("#302B42")};
  }
  void Buttons(string path,StackPanel group){
   group.Children.Clear();
   var rule=Rule(path);var current=rule==null?"auto":rule.action;
   foreach(var action in new[]{"auto","vpn","direct","block"}){
    if(action=="block"&&current!="block")continue;
    string label=action=="vpn"?"VPN":action=="direct"?"Прямо":action=="block"?"Блок":"Авто";
    bool active=action==current&&(profile.custom||rule==null);
    var button=RButton(label,()=>{
     if(Change(path,action))Buttons(path,group);
    },active);
    button.Height=29;button.FontSize=12;button.Margin=new Thickness(0);
    button.ToolTip=action=="auto"?"Убрать индивидуальное правило":action=="direct"&&Net.Kill?"Заблокировано Kill Switch":label;
    if(!active){button.Background=Brushes.Transparent;button.Foreground=ColorOf("#B8AFD4");}
    group.Children.Add(button);
   }
  }
  bool Change(string path,string action){
   var rule=Rule(path);
   if(action=="auto"){
    if(rule==null)return false;
    profile.entries.Remove(rule);
   }else{
    if(rule==null){
     rule=new RouteRule{kind="app",target=path,action=action};
     try{ValidateRoute(new RouteProfile{entries=profile.entries.Concat(new[]{rule}).ToList()});}
     catch(Exception){Status.Text="Проверьте путь к EXE и лимит в 256 правил на профиль.";return false;}
     profile.entries.Add(rule);
    }
    rule.action=action;profile.custom=true;
   }
   Summary();SaveSettings();return true;
  }
  static List<ProgramEntry> Examples(){
   return new[]{"Telegram","Discord","Firefox","Steam","Spotify","VLC","Visual Studio Code","Zoom","Thunderbird","OBS Studio","Opera"}.Select((s,i)=>new ProgramEntry{
    Name=s,Running=i<4,FileName=@"C:\Apps\"+(i==6?"Code":s)+".exe"
   }).ToList();
  }
  public void Test(){
   var path=programs[0].FileName;
   Search.Text=Path.GetFileName(path).ToUpperInvariant();
   Require(list.Items.Count==1,"program search");
   Search.Clear();win.UpdateLayout();
   var item=(ListBoxItem)list.ItemContainerGenerator.ContainerFromIndex(0);
   var row=(DockPanel)((Border)item.Content).Child;
   var group=(StackPanel)((Border)row.Children[1]).Child;
   Action<int> click=i=>((Button)group.Children[i]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
   click(1);Require(Rule(path).action=="vpn","program VPN");
   click(2);Require(Rule(path.ToUpperInvariant()).action=="direct","program direct");
   var second=programs[1].FileName;
   Change(second,"vpn");MergeRules();win.UpdateLayout();RenderExample("applications.png");
   var routes=new List<object>();
   AddAccessRules(routes,new List<object>());
   var firstRoute=(Dictionary<string,object>)routes[1];
   Require(((string[])firstRoute["process_path"])[0]==path&&(string)firstRoute["outbound"]=="bypass"&&(string)((Dictionary<string,object>)routes[2])["outbound"]=="vpn","app routes");
   var saved=json.Deserialize<RouteProfile>(json.Serialize(profile));ValidateRoute(saved);
   Require(saved.entries.Count==2,"program persistence");
   Change(path,"auto");Change(second,"auto");
   Require(Rule(path)==null,"program auto");Close();
   Require(appPicker==null&&Find<Grid>("Workspace").IsEnabled,"program close");
  }
 }
}
