<p align="center"><img src="installer/app.png" width="80" height="80" alt=""></p>
<h1 align="center">DICOMcraft Foot</h1>
<p align="center">A free DICOM viewer for Windows with orthopedic measurements and illustrated Excel reports.</p>

Run DICOMcraft-Foot.exe on Windows. [Korean guide](README.ko.md)

## Hindfoot alignment

Orient the heel down, then choose **Foot → Heel → New**. Use a separate card for each foot. Confirm Rt or Lt and the direction of the patient’s right on the displayed image. Verify the medial marker M against the radiograph. The landmarks alone cannot establish laterality.

For both the tibia and hindfoot, mark the two upper and two lower cortical boundaries. The axes connect pair midpoints. Mark the lowest calcaneal point for the signed perpendicular distance. The lower hindfoot pair estimates the ratio until you mark the two ends of the greatest calcaneal width. Positive angles and distances indicate valgus, negative values indicate varus. The ratio uses a separate directed convention. See [definitions and archive format](FOOT-FORMAT.md).

Select a result card to show its image or a metric to highlight its geometry. When marking maximum width, choose whether to also replace the lower axis pair. In **Edit markers**, drag to move, right-click to delete, click an empty location to replace, or press Ctrl+Z to undo.

Choose **Save FOOT** to preserve the series, measurements, calibration and notes. Reopen the archive to continue editing. Both filenames and archives may contain identifiable patient information. This software has not been clinically validated.

## Open and calibrate a JPEG

Choose **Home → Open → File** to select individual JPG or JPEG files. Folder scans remain DICOM-only. For JPEGs, choose **Calibration → 2 points**, click two points a known distance apart, and enter the distance in mm or cm. Both values update as you type. Choose **Apply** or press Esc to cancel.

Angle and Cobb tools work without calibration. Length and area tools prompt you to calibrate first. Choose **Start 2-point calibration** to calibrate and return to the selected tool. Applying a scale recalculates lengths and areas for that image using the same scale on both axes. Use **Foot → Units** to change display units. Reopening the file, closing all images or quitting clears its calibration. The original file stays unchanged.

**On first launch**, select **English** in the upper-right corner. The app starts in Korean. You can try the demo images before opening your own files.

On Windows, the app checks this repository for a newer stable release at launch and every six hours. The check sends no DICOM data or patient information. You can defer the update. Save your work to FOOT or HIP before confirming installation.

## Open a study

1. Drag DICOM files or folders into the window, or choose **Home → Open**. After installation, you can also right-click a folder or a `.dcm` file in File Explorer. On Windows 11, look under **Show more options**. Opening a file this way also loads nearby DICOM files in the same folder.
2. Use the left panel to group studies by date, site or patient. Check the patient name and ID before comparing images. Click a series to open it or right-click to compare it in another pane.
3. Scroll through the images. Press **Ctrl+T** for the timeline or **F1** for the full shortcut list.

**Save Heel work to FOOT and Cup work to HIP before closing or reopening the source.** Switching between loaded images keeps your work in memory. Reopening a file clears its annotations and undo history. The viewer leaves the original DICOM files unchanged.

## Measure and annotate

The **Foot** tab groups length, angle, Cobb angle, editing and unit controls. Launch with `--tab foot` to open it directly.

Use **Home** for windowing, pane layouts and synchronization. Drag with the zoom tool or use **Ctrl+wheel** to zoom around the pointer. Use **View** to toggle overlays, reference lines and patient details.

Under **Measure**, drag to measure length, draw a region of interest or add arrows and text. For a Cobb angle, draw two lines in sequence. Hold **Shift** to constrain a line to horizontal or vertical, a rectangle to a square, or an ellipse to a circle.

### Hip cup measurements

1. Select the image and choose **Measure → Cup → New**. Click at least three points along the circular outline.
2. Select **Ellipse** and place at least five points around the rim. Right-click an incorrect point to remove just that point.
3. When the outlines intersect twice, the viewer draws the connecting line and its perpendicular bisector. Choose **Set points** and select **Yes** to replace both intersections, **No** to use the automatic pair or **Cancel** to keep your current measurement. Hold Shift while picking to disable snapping. The **Labels** toggle shows the lettered points.
4. Choose **Rt** or **Lt** and enter a note. Select a card to highlight its measurement, or choose **Show all** to compare the cards on the current image.

Choose **Edit markers** to drag an existing point or right-click to remove it. If too few points remain, select **Circle** or **Ellipse** to replace a point, or press Esc to restore the last valid outline. Editing an outline clears its previous manual intersections. The green **Save HIP series** button brightens twice when a measurement is ready to save.

The card shows both the fitted ellipse angle and the intersection angle. The first equals atan(minor axis / major axis). For the second, draw the perpendicular bisector of a–b and use its lower intersection with the ellipse in the original image. The angle at a or b is measured between the chord and the line to that intersection. The gold arc switches to this angle when you confirm the points. If the chord midpoint lies outside the ellipse, the intersection angle is unavailable. The viewer uses pixels when spacing is unavailable. **Lengths are uncorrected for X-ray magnification.**

**3D view** overlays an estimated hemisphere based on the ellipse. A single projection cannot establish the true depth direction or implant shape. This software has not been clinically validated or certified as a medical device.

## Save a series and export reports

Choose **File → Save series annotations to HIP** or **Save HIP** in the Cup panel. A [HIP v2 archive](HIP-FORMAT.md) contains the original series, annotations, measurements, notes, view settings and one JPG per Cup card. You can also save a series with only general annotations. The archive limit is 256 MiB both compressed and expanded.

Open one HIP file to resume editing, or open several from **Home** to review them together. To edit a series in the review list, select **Open DICOM series · Edit**. Save again after making changes. Legacy HIP v1 files support review and export only.

- **Excel** places each annotated image beside its measurements and notes. A second sheet provides sortable data.
- **CSV** uses one row per HIP file with separate columns for each card. Import patient IDs as text to preserve leading zeros.
- **JPG** writes one annotated crop per card and a matching CSV. Crops use 3,000 pixels on the long edge of the X-ray region, 300 dpi and JPEG quality 98. Resampling does not restore missing source detail. The viewer draws no patient name or memo on the crop. Inspect the original for burned-in identifiers before sharing.
- The JPG filename is patient name–ID–age–sex–acquisition date–analysis date–side and memo. Unknown fields use NA. The filenames themselves contain patient data. If multiple cards would have the same name, the app adds a number.
- CSV and XLSX default to Cup-measurements-YYYYMMDD-HHMMSS in local time. On a conflict, keep both files with numbered names, overwrite or cancel. The CSV bundled with a JPG export lists the final names. Different image descriptions within the same patient, study and series are retained.

**Privacy:** HIP archives, exports and filenames may contain identifiable patient data. They are unencrypted. Keep them in an approved location and keep patient files out of GitHub issues.

## Build from source

Install Rust and the Windows build tools. For the GNU toolchain, add the w64devkit `bin` directory to your PATH or configure `dlltool` in Cargo.

```powershell
cargo test --release --locked
cargo build --release --locked
```

The executable is `target\release\DICOMcraft-Foot.exe`. To package it, install NSIS 3, set `NSIS_MAKENSIS` to the path of `makensis.exe`, and run `.\installer\build.ps1` after fetching the Windows GNU dependencies. Run `.\installer\check.ps1` to test installation, upgrade and removal in an isolated test location.

## Windows release signing

The [Windows release workflow](.github/workflows/windows-release.yml) supports Microsoft Artifact Signing for the portable EXE, Setup EXE and MSI. Signing requires a validated Azure Public Trust profile. See the [setup guide in Korean](installer/SIGNING.md).

## License

The viewer is free to use. The [license](LICENSE) permits inspection and unmodified builds and reserves program modifications to the author. The [HIP file format](HIP-FORMAT.md) is open for independent implementations.

## Development

Powered by Professor 안지용

The code was written using AI. Seon-Jin Yoon (윤선진) operated the AI tools.

---

<p align="center"><sub><a href="https://advancedcare.kr/">advancedcare.kr</a> &nbsp;·&nbsp; <a href="https://seonjinyoon.com/">seonjinyoon.com</a></sub></p>

# dicomcraft-foot
