use super::*;

/// A PDF with one page of 200 by 100 points: the left half is red.
pub(crate) fn red_pdf() -> Vec<u8> {
    let draw = "1 0 0 rg 0 0 100 100 re f";
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 4 0 R>>".to_owned(),
        format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()),
    ];
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut places = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        places.push(pdf.len());
        pdf += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let table = pdf.len();
    pdf += "xref\n0 5\n0000000000 65535 f \n";
    for place in places {
        pdf += &format!("{place:010} 00000 n \n");
    }
    pdf += &format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{table}\n%%EOF");
    pdf.into_bytes()
}

#[test]
fn a_pdf_page_becomes_a_picture() {
    let pdf = Pdf::new(red_pdf()).unwrap();
    let page = pdf_page(&pdf, 0, MAX_SIDE).unwrap();
    assert_eq!(page.size, [2048, 1024]);
    assert_eq!(page.image[(500, 500)], egui::Color32::from_rgb(255, 0, 0));
    assert_eq!(page.image[(1500, 500)], egui::Color32::WHITE);
    assert!(pdf_page(&pdf, 1, MAX_SIDE).is_none());
}

#[test]
fn large_pictures_are_made_smaller() {
    let mut png = std::io::Cursor::new(Vec::new());
    let large = image::RgbImage::from_pixel(4096, 10, image::Rgb([1, 2, 3]));
    large.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let ready = picture(png.get_ref(), MAX_SIDE).unwrap();
    assert_eq!((ready.size, ready.image.size), ([4096, 10], [2048, 5]));
    assert_eq!(ready.image[(9, 1)], egui::Color32::from_rgb(1, 2, 3));
    assert!(picture(b"\x89PNG but broken", MAX_SIDE).is_none());
}

#[test]
fn endless_work_is_left_alone() {
    let (go_on, wait) = mpsc::channel::<()>();
    let endless = move || wait.recv().ok().map(|()| 1);
    assert_eq!(in_time(Duration::ZERO, endless), None);
    assert_eq!(STUCK.load(Ordering::SeqCst), 1);
    // Others are still drawn.
    let usual = Duration::from_secs(20);
    assert_eq!(in_time(usual, || Some(2)), Some(2));
    assert_eq!(in_time(usual, || -> Option<u8> { panic!("broken") }), None);
    go_on.send(()).unwrap();
    while STUCK.load(Ordering::SeqCst) > 0 {
        std::thread::yield_now();
    }
}
