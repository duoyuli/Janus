using System.Runtime.InteropServices;
using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Avatar = Janus.People.Avatar;

namespace Janus.Employees;

/// <summary>A digital employee's face as it stands in the form, and the same to click and to drop a picture on.</summary>
internal sealed partial class EditedFace : View
{
    public EditedFace(AppStore root, EmployeesStore store, EmployeeEdit edit, double size)
    {
        var face = new Border();
        var button = Popover.Under(Parts.Bare(face, L.Text("数字员工头像"), () => { }), FacePicker.Room, close => new FacePicker(root, store, edit, close));
        ToolTipService.SetToolTip(button, L.Text("换头像：选张图片，也可以直接把图片拖进来"));
        (Content, AllowDrop, VerticalAlignment) = (button, true, VerticalAlignment.Center);
        DragOver += (_, e) => e.AcceptedOperation = Brought.Has(e.DataView, StandardDataFormats.StorageItems) ? DataPackageOperation.Copy : DataPackageOperation.None;
        Drop += async (_, e) =>
        {
            if (Brought.Has(e.DataView, StandardDataFormats.StorageItems)
                && await Brought.Dropped(e, root.Services.Effects, async data => (await data.GetStorageItemsAsync()).OfType<StorageFile>().FirstOrDefault()?.Path) is { } path) await FacePicker.Take(path, root, edit);
        };
        Watch(edit, () => face.Child = new Avatar(root, Person.Of(edit.Draft), size, edit.Picture), nameof(EmployeeEdit.Picture));
    }
}

/// <summary>The picture of a digital employee, a default face or one of the person's own; what it stands on is also the color it is told apart by where there is no room for a picture.</summary>
internal sealed partial class FacePicker : View
{
    /// <summary>Seven faces and the room round them.</summary>
    public const double Room = 7 * 40 + 6 * 6 + 28;

    private static readonly string[] Images = [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"];

    public FacePicker(AppStore root, EmployeesStore store, EmployeeEdit edit, Action close)
    {
        var faces = new Flow { Across = 6 };
        var choose = Parts.Plain(L.Text("选择图片…"), async () =>
        {
            close();
            if (await root.Services.Effects.PickFile(Images) is { } path) await Take(path, root, edit);
        });
        ToolTipService.SetToolTip(choose, L.Text("选张图片当头像，会裁成正方形"));
        Content = new Border { Child = Parts.Column(12, faces, choose, Parts.Text(L.Text("放不下头像的地方，用头像底色认出它。"), Face.Note, Theme.Faint, wrap: true)), Padding = new(7) };
        Watch(store, () =>
        {
            faces.Children.Clear();
            foreach (var (hash, image) in store.Faces)
            {
                var now = edit.Picture is { } chosen ? ReferenceEquals(chosen, image) : root.Employee(edit.Id)?.Avatar == hash;
                // The ring is round the picture and not the button's: put in the button's resources, its brush makes WinUI throw 0x800F0902.
                var face = new Border { Child = new Avatar(root, Person.Of(edit.Draft), 40, image), CornerRadius = Radius.Control };
                if (now) (face.BorderThickness, face.BorderBrush) = (new(2), Theme.Accent);
                var button = Parts.Bare(face, L.Text("默认头像"), () =>
                {
                    edit.Picture = image;
                    close();
                });
                if (now) AutomationProperties.SetItemStatus(button, L.Text("已选中"));
                faces.Children.Add(button);
            }
        }, nameof(EmployeesStore.Faces));
        _ = store.LoadFaces();
    }

    /// <summary>Take the image file at <paramref name="path"/> as the picture, saved with the employee; the service crops it square.</summary>
    public static async Task Take(string path, AppStore root, EmployeeEdit edit)
    {
        try
        {
            var image = await File.ReadAllBytesAsync(path);
            using var read = new MemoryStream(image).AsRandomAccessStream();
            await BitmapDecoder.CreateAsync(read);
            edit.Picture = image;
        }
        catch (Exception e) when (e is COMException or IOException or UnauthorizedAccessException or ArgumentException) { root.Show(L.Text("这个文件不是图片")); }
    }
}
