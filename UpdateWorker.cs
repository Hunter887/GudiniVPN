using System;
using System.IO;
using System.IO.Compression;
using System.Collections.Generic;
using System.Linq;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Windows;

partial class Gudini {
 // A copy in a unique sibling directory waits for the main process to release its files.
 static class UpdateWorker {
  static readonly string[] files={
   "README.txt","core/LICENSE","core/LICENSE-flags.txt","core/LICENSE-Manrope.txt","core/LICENSE-Xray.txt",
   "core/fonts/Manrope-400.ttf","core/fonts/Manrope-600.ttf","core/fonts/Manrope-700.ttf","core/fonts/Manrope-800.ttf",
   "core/libcronet.dll","core/sing-box.exe","core/xray.exe","Gudini.exe"
  };
  static bool Stage(string name){return Regex.IsMatch(name,@"^\.gudini-[a-f0-9]{32}\z");}
  public static string Package(string dir){return Path.Combine(dir,ZipEdition?"portable.zip":"setup.exe");}
  public static void Verify(string path,string expected){
   using(var stream=File.OpenRead(path))Verify(stream,expected);
  }
  static void Verify(Stream stream,string expected){
   using(var sha=SHA256.Create()){
    if(BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","").ToLowerInvariant()!=expected)throw new InvalidDataException();
    stream.Position=0;
   }
  }
  static void CheckDir(string path){
   if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new InvalidDataException();
  }
  public static void CleanDownload(string dir){
   try{
    if(!Stage(new DirectoryInfo(dir).Name))return;
    CheckDir(dir);
    File.Delete(Package(dir));File.Delete(Path.Combine(dir,"Updater.exe"));
    Directory.Delete(dir,false);
   }catch(IOException){}catch(UnauthorizedAccessException){}
  }
  public static void CleanPrevious(string name){
   if(!Stage(name))return;
   var dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,name);
   System.Threading.Tasks.Task.Run(()=>{
    for(int i=0;i<8&&Directory.Exists(dir);i++){
     System.Threading.Thread.Sleep(500);CleanDownload(dir);
    }
   });
  }
  static Version VersionOf(string exe){
   return new Version(FileVersionInfo.GetVersionInfo(exe).FileVersion.Trim());
  }
  static void Extract(Stream zip,string target,Version version){
   using(var archive=new ZipArchive(zip,ZipArchiveMode.Read,true)){
    if(archive.Entries.Count!=files.Length)throw new InvalidDataException();
    string prefix=archive.Entries[0].FullName.Split('/')[0]+"/";
    if(!Regex.IsMatch(prefix,@"^Gudini-(?:[0-9]+(?:\.[0-9]+){1,3}-)?Portable/\z"))throw new InvalidDataException();
    long total=0;
    foreach(string file in files){
     var entry=archive.GetEntry(prefix+file);
     if(entry==null||entry.Length<1||entry.Length>268435456-total)throw new InvalidDataException();
     string path=Path.Combine(target,file);
     Directory.CreateDirectory(Path.GetDirectoryName(path));
     using(var input=entry.Open())
     using(var output=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
      byte[] buf=new byte[65536];int n;
      while((n=input.Read(buf,0,buf.Length))>0){
       if(output.Length+n>entry.Length)throw new InvalidDataException();
       output.Write(buf,0,n);
      }
      if(output.Length!=entry.Length)throw new InvalidDataException();
      total+=output.Length;
     }
    }
   }
   if(VersionOf(Path.Combine(target,"Gudini.exe"))!=version)throw new InvalidDataException();
  }
  // The archive never supplies destination paths. In particular Data is never replaced.
  public static void Portable(Stream archive,string dir,string root,Version version){
   var fresh=Path.Combine(dir,"new");var backup=Path.Combine(dir,"old");
   if(Directory.Exists(fresh)||Directory.Exists(backup))throw new IOException();
   var written=new Stack<string>();
   bool keepBackup=false;
   try{
    Extract(archive,fresh,version);
    foreach(string folder in new[]{"core","core/fonts"}){
     var path=Path.Combine(root,folder);Directory.CreateDirectory(path);CheckDir(path);
    }
    foreach(string file in files){
     var dest=Path.Combine(root,file);var src=Path.Combine(fresh,file);
     if(File.Exists(dest)){
      CheckDir(dest);
      var old=Path.Combine(backup,file);
      Directory.CreateDirectory(Path.GetDirectoryName(old));
      File.Replace(src,dest,old);
     }else File.Move(src,dest);
     written.Push(file);
    }
   }catch{
    while(written.Count>0){
     var file=written.Pop();var dest=Path.Combine(root,file);var old=Path.Combine(backup,file);
     try{if(File.Exists(old))File.Replace(old,dest,null);else File.Delete(dest);}
     catch{keepBackup=true;}
    }
    if(keepBackup)throw new IOException("rollback");
    throw;
   }finally{
    // Only remove files we created, never traverse arbitrary subdirectories.
    foreach(var tree in new[]{fresh,backup}){
     if(tree==backup&&keepBackup)continue;
     try{
      foreach(var file in files)if(File.Exists(Path.Combine(tree,file)))File.Delete(Path.Combine(tree,file));
      foreach(var folder in new[]{"core/fonts","core",""})if(Directory.Exists(Path.Combine(tree,folder)))Directory.Delete(Path.Combine(tree,folder),false);
     }catch(IOException){}catch(UnauthorizedAccessException){}
    }
   }
  }
  static void Install(string setup,string root,Version version){
   if(VersionOf(setup)!=version)throw new InvalidDataException();
   var start=new ProcessStartInfo(setup,"/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=\""+root+"\""){
    WorkingDirectory=Path.GetDirectoryName(setup),UseShellExecute=false};
   using(var installer=Process.Start(start)){
    installer.WaitForExit();
    if(installer.ExitCode!=0||VersionOf(Path.Combine(root,"Gudini.exe"))!=version)throw new IOException();
   }
  }
  public static int Run(string[] args){
   var dir=new DirectoryInfo(AppDomain.CurrentDomain.BaseDirectory);
   Version version;int pid;
   if(args.Length!=4||!Stage(dir.Name)||dir.Parent==null||!Int32.TryParse(args[1],out pid)||pid<=0||
     !Version.TryParse(args[2],out version)||version<=CurrentBuild||!Regex.IsMatch(args[3],"^[0-9a-f]{64}$"))return 2;
   var root=dir.Parent.FullName;var exe=Path.Combine(root,"Gudini.exe");
   bool installed=false;
   try{
    CheckDir(dir.FullName);
    try{using(var parent=Process.GetProcessById(pid)){if(!parent.WaitForExit(60000))throw new TimeoutException();}}
    catch(ArgumentException){} // the previous process has already exited
    if(VersionOf(exe)!=CurrentBuild)throw new InvalidDataException();
    using(var sha=SHA256.Create())
    using(var app=File.OpenRead(exe))
     Verify(typeof(Gudini).Assembly.Location,BitConverter.ToString(sha.ComputeHash(app)).Replace("-","").ToLowerInvariant());
    string package=Package(dir.FullName);
    using(var stream=File.OpenRead(package)){
     Verify(stream,args[3]);
#if PORTABLE
     Portable(stream,dir.FullName,root,version);
#else
     Install(package,root,version);
#endif
     installed=true;
    }
   }catch(Exception e){
    Failure("Установка обновления",e);
    MessageBox.Show("Не удалось установить обновление. Проверьте права на папку Gudini и закройте другие копии программы.","Gudini",MessageBoxButton.OK,MessageBoxImage.Warning);
    if(e.Message=="rollback")return 4;
   }
   try{
    Process.Start(new ProcessStartInfo(exe,"--updated "+dir.Name){WorkingDirectory=root,UseShellExecute=false});
    return installed?0:1;
   }catch(Exception e){
    Failure("Запуск после обновления",e);MessageBox.Show("Запустите Gudini вручную.","Gudini");return 5;
   }
  }
 }
}
